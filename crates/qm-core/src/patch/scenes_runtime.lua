-- QuarterMaster: scenes (QM.Scenes, [scenes] in qm.toml, feature scenes)
-- A scene is a place between battles, or over one: a picture to pick from (layers, a camera,
-- hotspots), or a map to walk on (scenes_map_runtime.lua). They stack: one opens on top of
-- another and goes back to it.
--   QM.Scenes.define("mod:key", t)   the keys of [scenes.<key>], and functions: enter(scene, how),
--                                    leave(scene, how), update(scene, dt), draw(scene, w, h),
--                                    input(scene, what, ...)
--   QM.Scenes.start(id[, given])     goes on where the player left this mod's scenes, or opens id
--   QM.Scenes.open(id[, given]), go(id[, given])   on top of the open one; in its place
--   QM.Scenes.back([given]), leave(), close()      one down; out of them, with the place kept; the end
--   QM.Scenes.current(), stack(), is_open(id), on_map()
--   QM.Scenes.flag(mod, name[, value])             what a when or a needs asks for; kept in the save
--   QM.Scenes.act(action[, mod]), holds(condition[, mod])
--   QM.Scenes.talk(t), panel(t), say(who, text[, seconds])   t: a name in the scene, or a table
--   QM.Scenes.look(x, y[, zoom[, seconds]]), zoom_to(spot | box[, seconds])
--   QM.Scenes.battle(spec), battle_over(result)    out to a battle, and its result back
--   QM.Scenes.career()               the profile the scenes were opened from
-- Events: scene_opened(id, how), scene_closed(id).
-- What is kept is plain values in the career's save (player.qmScenes): the open scenes of each mod,
-- each scene's data, the flags, what was sold and who died. Nothing of the game is wrapped until a
-- mod defines a scene.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Scenes then
    local S = { defs = {}, order = {}, PAGE = 84, VIEW = "qm:scene" }
    _G.QM.Scenes = S
    local g = setmetatable({}, { __index = function(_, k) return love.graphics[k] end })
    local min, max, abs = math.min, math.max, math.abs
    local WIDE, HIGH = 1280, 720
    local live           -- { owner, list, page, profile, battle }: the scenes open now
    local ghost, fade    -- what a scene that opens is drawn out of: { scene, spot, into, t }; black, 1 to 0
    local clamp, glide -- a drawn scene's camera, below
    local passed = false -- the briefing is the game's own until the next battle

    local function G(name) return rawget(_G, name) end
    local function U() return _G.QM.UI end
    local function warn(msg, owner)
      if _G.QM.Log then _G.QM.Log.warn("Scenes", tostring(msg), owner) else print("[QM][Scenes] " .. tostring(msg)) end
    end
    local function num(v) return type(v) == "number" and v == v and abs(v) < math.huge and v or nil end
    local function emit(...) local E = _G.QM.Events if E and E.emit then E.emit(...) end end
    S.warn, S.num = warn, num

    -- A mod's function. One that fails is left out from then on, with one line in the log.
    local broken = setmetatable({}, { __mode = "k" })
    local function call(owner, what, fn, ...)
      if type(fn) ~= "function" or broken[fn] then return nil end
      local ok, a, b = pcall(fn, ...)
      if ok then return a, b end
      broken[fn] = true
      warn(tostring(owner) .. ": " .. what .. " failed and is left out: " .. tostring(a), owner)
    end
    S.call = call
    -- A function by its name: a global, or one a level into a global table.
    local told = {}
    local function named(name, owner)
      local fn = G(name)
      local t, f = name:match("^([%w_]+)%.([%w_]+)$")
      if t and type(G(t)) == "table" then fn = G(t)[f] end
      if type(fn) == "function" then return fn end
      if not told[name] then
        told[name] = true
        warn(tostring(owner) .. ": there is no function " .. name, owner)
      end
    end

    -- ---- what is kept -----------------------------------------------------------------------
    --- The profile the scenes were opened from: a map scene runs on one of its own.
    function S.career() return S.home or G("player") end
    local PARTS = { "chains", "data", "flags", "sold", "gone" }
    local function store()
      local p = S.career()
      if type(p) ~= "table" then return nil end
      if type(p.qmScenes) ~= "table" then p.qmScenes = {} end
      for _, k in ipairs(PARTS) do if type(p.qmScenes[k]) ~= "table" then p.qmScenes[k] = {} end end
      return p.qmScenes
    end
    S.store = store
    -- A copy the save can hold. What it can't (a function, a soldier's links back) is left out.
    local function plain(v, lost, depth)
      local t = type(v)
      if t == "string" or t == "boolean" or num(v) then return v end
      if t ~= "table" or (depth or 0) > 16 then
        if v ~= nil then lost[1] = t end
        return nil
      end
      local out = {}
      for k, x in pairs(v) do if type(k) == "string" or num(k) then out[k] = plain(x, lost, (depth or 0) + 1) end end
      return out
    end
    local function kept(v, owner, what)
      local lost = {}
      local out = plain(v, lost)
      if lost[1] then warn(tostring(owner) .. ": " .. what .. " holds a " .. lost[1] .. ", which a save can't keep; that is left out of it", owner) end
      return out
    end
    -- Runs a save of the career with every scene's data as plain values.
    local function saving(game, slot, profile, ...)
      local st = type(profile) == "table" and profile.qmScenes
      if type(st) ~= "table" or type(st.data) ~= "table" then return game(slot, profile, ...) end
      S.Map.note()
      local data = st.data
      st.data = {}
      for id, d in pairs(data) do st.data[id] = kept(d, id, "its data") end
      local ok, done, why = pcall(game, slot, profile, ...)
      st.data = data
      if not ok then error(done, 0) end
      return done, why
    end

    --- A mod's flag: set it with a value (nil or false takes it away), or ask for it without.
    function S.flag(owner, name, ...)
      local st = store()
      if not st then return nil end
      local mine = st.flags[owner]
      if select("#", ...) > 0 then
        local v = ...
        if type(mine) ~= "table" then mine = {} st.flags[owner] = mine end
        mine[name] = v ~= false and kept(v, owner, "the flag " .. tostring(name)) or nil
        S.stale = true
      end
      return type(mine) == "table" and mine[name] or nil
    end

    -- ---- conditions and actions -------------------------------------------------------------
    --- Whether a condition holds: a flag, "!flag", "MyMod.fn()", a function, or a list, all of which must.
    function S.holds(cond, owner)
      local scene = S.current()
      owner = owner or scene and scene.owner
      if cond == nil or cond == true then return true end
      if type(cond) == "function" then return call(owner, "a condition", cond, scene) and true or false end
      if type(cond) == "table" then
        for _, c in ipairs(cond) do if not S.holds(c, owner) then return false end end
        return true
      end
      if type(cond) ~= "string" then return false end
      local no, name = cond:match("^(!?)%s*(.-)%s*$")
      local fn, v = name:match("^(.-)%(%)$"), nil
      if fn then
        local f = named(fn, owner)
        v = f and call(owner, fn, f, scene)
      else v = S.flag(owner, name) end
      return (v and true or false) == (no == "")
    end

    local function each(v, fn)
      if type(v) == "table" then for _, x in ipairs(v) do fn(x) end elseif v ~= nil then fn(v) end
    end
    --- An id with its mod: "docks" is the asking mod's own.
    local function resolve(id, owner)
      id = tostring(id)
      return id:find(":", 1, true) and id or tostring(owner) .. ":" .. id
    end
    S.resolve = resolve

    --- What a price comes to in words: "5 supplies".
    function S.price_text(price)
      local out, R = {}, _G.QM.Resources
      if type(price) ~= "table" then return "" end
      for name, n in pairs(price) do
        local d = R and R.find and R.find(name)
        out[#out + 1] = tostring(n) .. " " .. (d and d.label or tostring(name))
      end
      table.sort(out)
      return table.concat(out, ", ")
    end
    --- Whether the commander has a price ({ resource = amount }).
    function S.can_pay(price)
      if type(price) ~= "table" or next(price) == nil then return true end
      local R = _G.QM.Resources
      return R ~= nil and R.can ~= nil and R.can(nil, price) == true
    end

    local function no_sound() local s = G("poop") if s and s.clone then s:clone():play() end end
    --- Does an action: a function, a function's name, or a table of the keys below. `who` is the spot,
    --- person or item it came from. Returns false when it was refused.
    function S.act(a, owner, who)
      local scene = S.current()
      owner = owner or scene and scene.owner
      if type(a) == "string" then a = named(a, owner) end
      if type(a) == "function" then return call(owner, "an action", a, scene, who) end
      if type(a) ~= "table" then return nil end
      if not S.can_pay(a.price) then no_sound() return false end
      -- The mod's function first: it may refuse, and then nothing is paid.
      if a.run ~= nil then
        local fn = type(a.run) == "string" and named(a.run, owner) or a.run
        if call(owner, "run", fn, scene, who) == false then no_sound() return false end
      end
      if a.price then _G.QM.Resources.spend(nil, a.price) end
      for name, n in pairs(type(a.give) == "table" and a.give or {}) do
        local R = _G.QM.Resources
        if not (R and R.give and R.give(nil, name, n)) then warn(tostring(owner) .. ": give: the commander has no resource " .. tostring(name), owner) end
      end
      each(a.set, function(f) S.flag(owner, f, true) end)
      each(a.clear, function(f) S.flag(owner, f, nil) end)
      if a.play then S.sound(a.play, owner) end
      -- The function may have opened another scene already.
      if S.current() ~= scene then return true end
      if a.say then S.say(who and who.person and who or "you", a.say) end
      if a.move then S.Map.put(scene, a.move) end
      if a.talk then S.talk(a.talk, who) end
      if a.panel then S.panel(a.panel) end
      if a.fight then S.Map.fight(a.fight) end
      if a.open then S.open(resolve(a.open, owner), a.given, who)
      elseif a.go then S.go(resolve(a.go, owner), a.given)
      elseif a.back then S.back(a.given)
      elseif a.battle ~= nil then S.battle(a.battle) end
      return true
    end

    -- ---- the registry -----------------------------------------------------------------------
    --- A scene. Again with the same id: in its place, from the next time it is opened.
    function S.define(id, t)
      local owner = type(id) == "string" and id:match("^([a-z0-9_%-]+):.+$")
      if not owner or type(t) ~= "table" then
        warn("define(\"mod_id:scene\", table) expected, not " .. tostring(id))
        return false
      end
      if not S.defs[id] then S.order[#S.order + 1] = id end
      S.defs[id] = setmetatable({ id = id, owner = owner, is_map = t.map ~= nil or t.floor ~= nil }, { __index = t })
      S.install()
      return true
    end
    function S.load(owner, t)
      local keys = {}
      for key in pairs(type(t) == "table" and t or {}) do keys[#keys + 1] = key end
      table.sort(keys)
      for _, key in ipairs(keys) do S.define(owner .. ":" .. key, t[key]) end
    end
    --- Takes a scene away; an open one stays until it is left.
    function S.remove(id)
      S.defs[id] = nil
      for i = #S.order, 1, -1 do if S.order[i] == id then table.remove(S.order, i) end end
    end

    --- The scene on top: { id, owner, data (its own, kept in the save), given (what open handed it), def }.
    function S.current() return live and live.list[#live.list] or nil end
    function S.stack()
      local out = {}
      for i, s in ipairs(live and live.list or {}) do out[i] = s.id end
      return out
    end
    function S.is_open(id)
      for _, s in ipairs(live and live.list or {}) do if s.id == id then return true end end
      return false
    end
    --- Whether the game is on a scene's map, which is not a battle.
    function S.on_map() return S.home ~= nil end
    --- The page of QM.UI the scenes are drawn as, while one is on the screen.
    function S.page()
      if not live or #live.list == 0 then return nil end
      local p = G("player")
      if type(p) ~= "table" then return nil end
      if p.gameState == 0 then return (live.battle or S.home) and S.VIEW or nil end
      return G("menuPage") == S.PAGE and S.VIEW or nil
    end
    --- What is behind an overlay stands still, unless it says pause = false.
    S.frozen = function()
      for _, s in ipairs(live and live.list or {}) do
        if (s.def.overlay or live.battle) and s.def.pause ~= false then return true end
      end
      return false
    end

    local function make(id, given, keep)
      local def, st = S.defs[id], store()
      if not def or not st then return nil end
      if type(st.data[id]) ~= "table" then st.data[id] = {} end
      keep = keep or { id = id, given = kept(given, def.owner, "what " .. id .. " is given") }
      return { id = id, owner = def.owner, def = def, data = st.data[id], given = given ~= nil and given or keep.given, kept = keep, age = 0 }
    end
    -- The open scenes, as the save has them. Over a battle there is nothing to come back to.
    local function remember()
      if not live or live.battle then return end
      local list = {}
      for i, s in ipairs(live.list) do list[i] = s.kept end
      store().chains[live.owner] = #list > 0 and list or nil
    end
    local function base()
      for i = #(live and live.list or {}), 1, -1 do if not live.list[i].def.overlay then return live.list[i], i end end
    end

    local function forget_music() for _, k in ipairs({ "music", "ambient" }) do if S[k] then S[k].source:stop() S[k] = nil end end end
    -- Sounds: a file of the mod's, or one of the game's by its name.
    local loaded = {}
    local function source(name, owner, stream)
      if type(name) ~= "string" then return nil end
      if not name:find("[/%.]") then
        local s = G(name)
        if s and s.clone then return s:clone() end
        warn(tostring(owner) .. ": the game has no sound " .. name, owner)
        return nil
      end
      local key = owner .. "/" .. name
      if loaded[key] == nil then
        local bytes = _G.QM.Files and _G.QM.Files.read(owner, name)
        local ok, s = pcall(function() return love.audio.newSource(love.filesystem.newFileData(bytes, name:match("[^/\\]+$")), stream and "stream" or "static") end)
        if not (bytes and ok) then warn(tostring(owner) .. ": the sound " .. name .. " can't be read", owner) end
        loaded[key] = bytes and ok and s or false
      end
      return loaded[key] and loaded[key]:clone() or nil
    end
    function S.sound(name, owner) local s = source(name, owner) if s then s:play() end end
    local function play()
      for _, k in ipairs({ "music", "ambient" }) do
        local want, owner
        for i = #(live and live.list or {}), 1, -1 do
          local d = live.list[i].def
          local v = k == "music" and d.music or k == "ambient" and d.sound
          if v then want, owner = v, live.list[i].owner break end
        end
        if k == "music" and (S.career() or {}).option_music ~= 1 then want = nil end
        if S[k] and (S[k].name ~= want or not S[k].source:isPlaying()) then S[k].source:stop() S[k] = nil end
        if want and not S[k] then
          local s = source(want, owner, true)
          if s then
            s:setLooping(true)
            s:play()
            S[k] = { name = want, source = s }
          end
        end
      end
    end

    local function fresh_camera(scene)
      if scene.def.is_map or scene.cam then return end
      local d = scene.def
      local first = type(d.layers) == "table" and d.layers[1]
      local w, h = WIDE, HIGH
      if type(d.size) == "table" then w, h = num(d.size[1]) or w, num(d.size[2]) or h
      elseif first then
        local img = S.image(first.image, scene.owner)
        if img then w, h = img:getWidth() * (num(first.scale) or 1), img:getHeight() * (num(first.scale) or 1) end
      end
      local c = type(d.camera) == "table" and d.camera or {}
      local fit = max(WIDE / w, HIGH / h)
      scene.w, scene.h = w, h
      scene.least, scene.most = max(num(c.min) or fit, fit), max(num(c.max) or max(4, fit), fit)
      scene.cam = { x = c.at and c.at[1] or w / 2, y = c.at and c.at[2] or h / 2, zoom = max(scene.least, min(scene.most, num(c.zoom) or fit)) }
      clamp(scene)
    end

    -- Puts what is open on the screen: the map of the lowest one that covers it all, or the page.
    local function show(how)
      local under = base()
      for _, s in ipairs(live.list) do fresh_camera(s) end
      S.Map.stage(under and under.def.is_map and under or nil)
      if under and not under.def.is_map and not live.battle then
        player.gameState = 1
        menuPage, mouseOverText, contextualText = S.PAGE, "", ""
      end
      live.profile = S.career()
      S.stale = true
      remember()
      play()
      local top = S.current()
      top.focus_at, top.focus = nil, {}
      call(top.owner, top.id .. "'s enter", top.def.enter, top, how)
      emit("scene_opened", top.id, how)
    end
    local function gone(scene, how)
      call(scene.owner, scene.id .. "'s leave", scene.def.leave, scene, how)
      S.Map.drop(scene)
      emit("scene_closed", scene.id)
    end
    -- Nothing open any more: back to the page it began from.
    local function out(page)
      local was = live
      S.Map.stage(nil)
      live, ghost, fade = nil, nil, nil
      forget_music()
      if was and not was.battle and type(G("player")) == "table" then
        player.gameState = 1
        menuPage, mouseOverText = page or was.page or 1, ""
      end
    end

    local function begin(owner)
      local p = G("player")
      if type(p) ~= "table" then return nil end
      -- The briefing and the first screen are no place to go back to from a scene.
      local page = G("menuPage")
      live = { owner = owner, list = {}, battle = p.gameState == 0 or nil, page = page ~= 6 and page ~= 0 and page or 1 }
      return live
    end

    --- Opens a scene on top of the one there is. `from`: the spot it is opened through, for a scene whose
    --- picture grows out of it.
    function S.open(id, given, from)
      local top = S.current()
      id = resolve(id, top and top.owner)
      local def = S.defs[id]
      if not def then warn("there is no scene " .. id, id:match("^(.-):")) return false end
      if (live and live.battle or not live and type(G("player")) == "table" and player.gameState == 0) and def.is_map then
        warn(id .. " has a map, so it can't open over a battle; an overlay or a drawn scene can", def.owner)
        return false
      end
      if not live and not begin(def.owner) then return false end
      local scene = make(id, given)
      if not scene then return false end
      local into = type(from) == "table" and from.def and from.def.into
      ghost = top and top.cam and not def.is_map and into and { scene = top, spot = from, into = into, t = 0, zoom = { top.cam.x, top.cam.y, top.cam.zoom } } or nil
      scene.kept.into = ghost and { from.id, into } or nil
      fade = not ghost and not def.overlay and 1 or nil
      live.list[#live.list + 1] = scene
      show({ kind = "open", from = top and top.id, given = given })
      return true
    end
    --- In place of the one on top.
    function S.go(id, given)
      local top = S.current()
      if not top then return S.open(id, given) end
      id = resolve(id, top.owner)
      local def = S.defs[id]
      if not def then warn("there is no scene " .. id, top.owner) return false end
      if def.is_map and live.battle then return S.open(id, given) end
      table.remove(live.list)
      gone(top, { kind = "go", to = id })
      local scene = make(id, given)
      ghost, fade = nil, not def.overlay and 1 or nil
      live.list[#live.list + 1] = scene
      show({ kind = "open", from = top.id, given = given })
      return true
    end
    --- Back to the one below, or out of the scenes from the last one.
    function S.back(given)
      local top = S.current()
      if not top then return false end
      if #live.list == 1 then return S.close(given) end
      table.remove(live.list)
      gone(top, { kind = "back", given = given })
      local below, link = S.current(), top.kept.into
      local spot = link and top.cam and below.cam and S.spot(link[1], below)
      ghost = spot and { scene = top, spot = S.spot(link[2], top), into = link[1], t = 0, back = true, zoom = { top.cam.x, top.cam.y, top.cam.zoom } } or nil
      if ghost and not ghost.spot then ghost = nil end
      fade = not ghost and not top.def.overlay and 1 or nil
      show({ kind = "back", from = top.id, given = given })
      return true
    end
    --- Ends them all: start opens the first one again.
    function S.close(given)
      if not live then return false end
      while #live.list > 0 do gone(table.remove(live.list), { kind = "close", given = given }) end
      if not live.battle then store().chains[live.owner] = nil end
      out()
      return true
    end
    --- Out of the scenes; start goes on where the player was.
    function S.leave()
      if not live then return false end
      if live.battle then return S.close() end
      remember()
      S.Map.note()
      for i = #live.list, 1, -1 do call(live.list[i].owner, live.list[i].id .. "'s leave", live.list[i].def.leave, live.list[i], { kind = "leave" }) end
      out()
      return true
    end
    -- The scenes of a mod as they were left.
    local function restore(owner, how)
      local chain = store() and store().chains[owner]
      if type(chain) ~= "table" or #chain == 0 or live then return false end
      if not begin(owner) or live.battle then live = nil return false end
      for _, k in ipairs(chain) do
        local s = make(k.id, nil, k)
        if s then live.list[#live.list + 1] = s else warn("the save's scene " .. tostring(k.id) .. " is no longer there; it is left out", owner) end
      end
      if #live.list == 0 then live = nil return false end
      fade = 1
      show(how)
      return true
    end
    function S.start(id, given)
      if live then return S.open(id, given) end
      local owner = tostring(id):match("^(.-):")
      if not S.defs[id] then warn("there is no scene " .. tostring(id), owner) return false end
      return restore(owner, { kind = "load" }) or S.open(id, given)
    end

    -- ---- out to a battle, and back ----------------------------------------------------------
    -- The one join to what starts battles. QM.Mode.start (feature game_modes) takes a table and is there
    -- while one of a mod's modes is open. "campaign" is the Campaign's next battle, "briefing" its page.
    function S.launch(spec)
      if type(spec) == "table" then
        local Mode = _G.QM.Mode
        if Mode and type(Mode.start) == "function" then return Mode.start(spec) end
        return false, "a battle from a table needs one of the mod's game modes to be open (QM.Mode.start)"
      end
      if player.gameType ~= 0 or player.mazocore then return false, "\"" .. tostring(spec) .. "\" is the Campaign's, and this profile isn't in it" end
      passed = true
      menu_campaignButton()
      if spec == "campaign" and G("menuPage") == 6 then menu_goButton() end
      return true
    end
    --- Leaves the scenes for a battle. They open again where they were with its result (enter's how is
    --- { kind = "battle", result = ... }), once it is over and its report closed.
    function S.battle(spec)
      local st, owner = store(), live and live.owner
      if not st or live and live.battle then return false end
      if spec == true then spec = "campaign" end
      if type(spec) == "string" and spec ~= "campaign" and spec ~= "briefing" then
        local fn = named(spec, owner)
        spec = fn and call(owner, spec, fn, S.current())
        if spec == nil then return false end
      end
      if live then S.leave() end
      st.battle = owner and { owner = owner } or nil
      local ok, done, why = pcall(S.launch, spec)
      if ok and done ~= false then return true end
      warn(tostring(owner) .. ": the battle did not start: " .. tostring(ok and why or done), owner)
      st.battle = nil
      if owner then restore(owner, { kind = "load" }) end
      return false
    end
    --- The result of the battle a scene left for. A game mode's finished(result) hands it on with this.
    function S.battle_over(result)
      local st = store()
      if not st or type(st.battle) ~= "table" or live then return false end
      local owner = st.battle.owner
      st.battle = nil
      return restore(owner, { kind = "battle", result = result })
    end

    -- ---- the camera of a drawn scene --------------------------------------------------------
    local function hold(v, screen, length, zoom)
      local half = screen / 2 / zoom
      if 2 * half >= length then return length / 2 end
      return max(half, min(length - half, v))
    end
    clamp = function(scene)
      local c = scene.cam
      c.zoom = max(scene.least, min(scene.most, c.zoom))
      c.x, c.y = hold(c.x, WIDE, scene.w, c.zoom), hold(c.y, HIGH, scene.h, c.zoom)
    end
    local function smooth(t) t = max(0, min(1, t)) return t * t * (3 - 2 * t) end
    --- The camera to a spot of the scene, at a zoom, over so many seconds (0.8; 0: at once).
    function S.look(x, y, zoom, seconds)
      local s = S.current()
      if not s then return false end
      if s.def.is_map then return S.Map.look(s, x, y, num(seconds) or 0.8) end
      local c, to = s.cam, { cam = {}, w = s.w, h = s.h, least = s.least, most = s.most }
      to.cam.x, to.cam.y, to.cam.zoom = num(x) or c.x, num(y) or c.y, num(zoom) or c.zoom
      clamp(to)
      s.glide = { from = { c.x, c.y, c.zoom }, to = to.cam, t = 0, seconds = max(0.001, num(seconds) or 0.8) }
      if (num(seconds) or 1) <= 0 then glide(s, 1) end
      return true
    end
    -- Straight into the spot: while the zoom grows evenly to the eye, the spot moves to the middle at the
    -- rate the view gets smaller.
    glide = function(s, dt)
      local m = s.glide
      m.t = min(1, m.t + dt / m.seconds)
      local k, a, b = smooth(m.t), m.from, m.to
      local z = a[3] * (b.zoom / a[3]) ^ k
      local part = k
      if abs(b.zoom / a[3] - 1) > 0.01 then part = (1 / a[3] - 1 / z) / (1 / a[3] - 1 / b.zoom) end
      s.cam.x, s.cam.y, s.cam.zoom = a[1] + (b.x - a[1]) * part, a[2] + (b.y - a[2]) * part, z
      if m.t >= 1 then s.glide = nil end
    end
    --- To a spot by its id, or a box { x0, y0, x1, y1 }, so that it fills most of the screen.
    function S.zoom_to(what, seconds)
      local s = S.current()
      if not s then return false end
      local b = type(what) == "table" and what.def == nil and what or S.bounds(type(what) == "table" and what or S.spot(what, s))
      if not b then return false end
      return S.look((b[1] + b[3]) / 2, (b[2] + b[4]) / 2, min(WIDE * 0.7 / max(1, b[3] - b[1]), HIGH * 0.7 / max(1, b[4] - b[2])), seconds)
    end
    local function to_screen(scene, x, y)
      if scene.def.is_map then return _G.QM.Camera.to_screen(x, y) end
      local c = scene.cam
      return WIDE / 2 + (x - c.x) * c.zoom, HIGH / 2 + (y - c.y) * c.zoom
    end
    local function to_world(scene, x, y)
      if scene.def.is_map then return _G.QM.Camera.to_map(x, y) end
      local c = scene.cam
      return c.x + (x - WIDE / 2) / c.zoom, c.y + (y - HIGH / 2) / c.zoom
    end
    S.to_screen, S.to_world = to_screen, to_world

    -- ---- spots ------------------------------------------------------------------------------
    -- { id, def, shown, locked }: made once for a scene, looked at again as flags change.
    function S.spots(scene)
      if not scene.spots then
        scene.spots = {}
        for i, d in ipairs(type(scene.def.spots) == "table" and scene.def.spots or {}) do
          scene.spots[i] = { id = d.id or i, def = d, scene = scene }
        end
      end
      return scene.spots
    end
    --- A spot of the open scene by its id: { id, def, shown, locked }.
    function S.spot(id, scene)
      scene = scene or S.current()
      for _, s in ipairs(scene and S.spots(scene) or {}) do if s.id == id then return s end end
    end
    --- The box round a spot, x0, y0, x1, y1.
    function S.bounds(spot)
      local d = spot and spot.def
      if not d then return nil end
      if d.box then return d.box end
      if d.points then
        local b = { math.huge, math.huge, -math.huge, -math.huge }
        for _, p in ipairs(d.points) do b[1], b[2], b[3], b[4] = min(b[1], p[1]), min(b[2], p[2]), max(b[3], p[1]), max(b[4], p[2]) end
        return b
      end
      local r = num(d.r) or 40
      if not d.at then return nil end
      return { d.at[1] - r, d.at[2] - r, d.at[1] + r, d.at[2] + r }
    end
    local function inside(spot, x, y)
      local d, b = spot.def, S.bounds(spot)
      if not b or x < b[1] or x > b[3] or y < b[2] or y > b[4] then return false end
      if d.box then return true end
      if not d.points then return (x - d.at[1]) ^ 2 + (y - d.at[2]) ^ 2 <= (num(d.r) or 40) ^ 2 end
      local odd, j = false, #d.points
      for i, p in ipairs(d.points) do
        local q = d.points[j]
        if (p[2] > y) ~= (q[2] > y) and x < (q[1] - p[1]) * (y - p[2]) / (q[2] - p[2]) + p[1] then odd = not odd end
        j = i
      end
      return odd
    end
    local ACTIONS = { "talk", "panel", "open", "go", "back", "move", "say", "set", "clear", "price", "give", "fight", "battle", "run", "play" }
    --- Whether a table (or function) does anything when it is used.
    function S.acts(d)
      if type(d) == "function" then return true end
      for _, k in ipairs(ACTIONS) do if d[k] ~= nil then return true end end
      return d.on_use ~= nil or d.zoom == true
    end
    local function refresh(scene)
      for _, s in ipairs(S.spots(scene)) do
        s.shown = S.holds(s.def.when, scene.owner)
        s.locked = not S.holds(s.def.needs, scene.owner)
      end
      if scene.def.is_map then S.Map.refresh(scene) end
    end
    --- Uses a spot or a person, as a click on it does.
    function S.use(what)
      local scene = S.current()
      local d = what and what.def
      if not (scene and d) then return false end
      what.locked = not S.holds(d.needs, scene.owner)
      if what.locked then
        no_sound()
        if d.locked then S.say(scene.def.is_map and "you" or what, d.locked) end
        return false
      end
      if d.zoom == true then S.zoom_to(what) end
      if type(d.on_use) == "function" then return call(scene.owner, "on_use", d.on_use, scene, what) end
      return S.act(d, scene.owner, what)
    end
    -- What is under a place of the screen: people before things, the last given before the first.
    local function under(scene, sx, sy)
      local x, y = to_world(scene, sx, sy)
      local p = scene.def.is_map and S.Map.person_at(scene, x, y)
      if p then return p end
      local list = S.spots(scene)
      for i = #list, 1, -1 do if list[i].shown and inside(list[i], x, y) then return list[i] end end
    end

    -- ---- words, talks and panels ------------------------------------------------------------
    --- Words over a head for a few seconds. who: "you", a person's id, a person or a spot.
    function S.say(who, text, seconds)
      local scene = S.current()
      if not scene then return false end
      text = type(text) == "table" and text[love.math.random(#text)] or tostring(text)
      if type(who) ~= "table" then who = scene.def.is_map and S.Map.person(who, scene) or S.spot(who, scene) or "screen" end
      scene.words = scene.words or {}
      scene.words[who] = { text = text, left = num(seconds) or 2 + #text / 18 }
      return true
    end
    local function node(kind, t, scene)
      if type(t) == "table" then return t end
      local list = scene.def[kind]
      local d = type(list) == "table" and list[t]
      if not d then warn(scene.id .. " has no " .. kind .. "." .. tostring(t), scene.owner) end
      return d
    end
    --- Opens a talk of the scene's (or a table like one): lines, then choices.
    function S.talk(t, who)
      local scene = S.current()
      local d = scene and node("talks", t, scene)
      if not d then return false end
      local text = d.text
      if type(text) == "function" then text = call(scene.owner, "a talk's text", text, scene) end
      scene.talk = { def = d, lines = type(text) == "table" and text or { text or "" }, line = 1, who = who }
      scene.panel, scene.focus_at = nil, nil
      if who and who.person then S.Map.face_you(scene, who) end
      return true
    end
    --- Opens a panel: a title, a text and a list to pick or buy from, or its own draw(x, y, w, h, scene).
    function S.panel(t)
      local scene = S.current()
      local d = scene and node("panels", t, scene)
      if not d then return false end
      scene.panel = { def = d, key = type(t) == "string" and t or tostring(d.title), page = 1 }
      scene.talk, scene.focus_at = nil, nil
      return true
    end
    --- Closes the open talk or panel.
    function S.hush()
      local scene = S.current()
      if not scene or not (scene.talk or scene.panel) then return false end
      scene.talk, scene.panel, scene.focus_at = nil, nil, nil
      return true
    end
    local function choose(scene, c)
      local who = scene.talk and scene.talk.who
      scene.talk, scene.focus_at = nil, nil
      if S.act(c, scene.owner, who) ~= false and c.to and S.current() == scene then S.talk(c.to, who) end
    end
    local function talk_on(scene)
      local t = scene.talk
      if t.line < #t.lines then t.line, scene.focus_at = t.line + 1, nil return end
      choose(scene, t.def)
    end
    local function sold_key(scene, panel, i, item) return scene.id .. "/" .. panel.key .. "/" .. tostring(item.id or item.name or i) end
    --- How many of an item are left; nil for no end of them.
    local function left(scene, panel, i, item)
      if not num(item.left) then return nil end
      return max(0, item.left - (num(store().sold[sold_key(scene, panel, i, item)]) or 0))
    end
    local function take(scene, panel, i, item)
      if S.act(item, scene.owner, item) == false then return end
      if num(item.left) then
        local sold, key = store().sold, sold_key(scene, panel, i, item)
        sold[key] = (num(sold[key]) or 0) + 1
      end
      if item.done and S.current() == scene and scene.panel == panel then S.hush() end
    end
    --- Sold items come back: all of a panel's, or one item's.
    function S.restock(id, panel, item)
      local prefix = id .. "/" .. panel .. "/" .. (item and tostring(item) or "")
      for k in pairs(store().sold) do if k == prefix or not item and k:sub(1, #prefix) == prefix then store().sold[k] = nil end end
    end

    -- ---- drawing ----------------------------------------------------------------------------
    local images = {}
    --- A picture: a file of the mod's, or one of the game's by its name; nil when there is none.
    function S.image(name, owner)
      if type(name) ~= "string" then return name end
      if not name:find("[/%.]") then return G(name) end
      local key = tostring(owner) .. "/" .. name
      if images[key] == nil then
        images[key] = _G.QM.Files and _G.QM.Files.image(owner, name) or false
        if not images[key] then warn(tostring(owner) .. ": the picture " .. name .. " can't be read", owner) end
      end
      return images[key] or nil
    end

    -- What the keyboard moves over, as it is drawn.
    local function target(scene, x, y, w, h, run)
      scene.focus[#scene.focus + 1] = { x, y, w, h, run }
      if scene.focus_at == #scene.focus then
        local c = U().colors.accent
        g.setColor(c[1] / 255, c[2] / 255, c[3] / 255)
        g.setLineWidth(2)
        g.rectangle("line", x - 3, y - 3, w + 6, h + 6)
        return true
      end
    end
    local function button(scene, label, x, y, w, h, run, state)
      local hot = U().button(label, x, y, w, h, { run = run, state = state })
      -- One that is off keeps its place under the keys, and its number.
      target(scene, x, y, w, h, state == "off" and no_sound or run)
      return hot
    end

    local function layers(scene, cam, alpha)
      local w, h = scene.w, scene.h
      for _, l in ipairs(type(scene.def.layers) == "table" and scene.def.layers or {}) do
        local img = S.image(l.image, scene.owner)
        if img and S.holds(l.when, scene.owner) then
          local depth, k = num(l.depth) or 1, num(l.scale) or 1
          g.push()
          g.translate(WIDE / 2, HIGH / 2)
          g.scale(cam.zoom ^ depth)
          g.translate(-w / 2 - (cam.x - w / 2) * depth, -h / 2 - (cam.y - h / 2) * depth)
          g.setColor(1, 1, 1, (num(l.alpha) or 1) * alpha)
          local x, y = l.at and l.at[1] or 0, l.at and l.at[2] or 0
          if type(l.drift) == "table" then
            -- One that drifts goes on for ever: laid side by side over the scene.
            local iw, ih = img:getWidth() * k, img:getHeight() * k
            local dx, dy = (x + scene.age * (num(l.drift[1]) or 0)) % iw - iw, (y + scene.age * (num(l.drift[2]) or 0)) % ih - ih
            for i = 0, math.ceil(w / iw) + 1 do for j = 0, math.ceil(h / ih) + 1 do g.draw(img, dx + i * iw, dy + j * ih, 0, k, k) end end
          else g.draw(img, x, y, 0, k, k) end
          g.pop()
        end
      end
    end

    local function outline(scene, spot)
      local d, c = spot.def, spot.locked and U().colors.dim or U().colors.link
      g.setColor(c[1] / 255, c[2] / 255, c[3] / 255, 0.9)
      g.setLineWidth(2)
      if d.points then
        local flat = {}
        for _, p in ipairs(d.points) do flat[#flat + 1], flat[#flat + 2] = to_screen(scene, p[1], p[2]) end
        if #flat >= 6 then g.polygon("line", flat) end
      elseif d.box then
        local x0, y0 = to_screen(scene, d.box[1], d.box[2])
        local x1, y1 = to_screen(scene, d.box[3], d.box[4])
        g.rectangle("line", x0, y0, x1 - x0, y1 - y0)
      elseif d.at then
        local x, y = to_screen(scene, d.at[1], d.at[2])
        local ex = to_screen(scene, d.at[1] + (num(d.r) or 40), d.at[2])
        g.circle("line", x, y, ex - x)
      end
    end
    -- A thing's place on the screen.
    local function place_of(scene, what)
      local b
      if what.person then b = { what.s.x - 22, what.s.y - 22, what.s.x + 22, what.s.y + 22 } else b = S.bounds(what) end
      local x0, y0 = to_screen(scene, b[1], b[2])
      local x1, y1 = to_screen(scene, b[3], b[4])
      return x0, y0, x1 - x0, y1 - y0
    end
    -- Words on a dark strip, so they read on any picture. x: their middle, y: their top.
    local function strip(text, x, y, color)
      local u = U()
      local f = u.font(18)
      local w = f:getWidth(u.shown(text)) + 20
      x = max(w / 2 + 8, min(WIDE - w / 2 - 8, x))
      g.setColor(0, 0, 0, 0.62)
      g.rectangle("fill", x - w / 2, y, w, f:getHeight() + 6, 4)
      u.text(text, x - w / 2, y + 3, w, 18, color, "center")
    end
    local function word(scene, what)
      local d = what.def
      if not d.name and not d.text then return end
      local x, y, w, h = place_of(scene, what)
      local note = what.locked and d.locked or d.text or ""
      local rows = d.price and { { "Price", S.price_text(d.price) } } or nil
      U().tip(d.name or "", what.person and not d.text and "" or note, rows, { x, y, w, h })
    end

    local function draw_spots(scene, busy)
      local u, mx, my = U(), love.mouse.getPosition()
      local hot = not busy and u.inside(0, 0, WIDE, HIGH) and under(scene, mx, my) or nil
      local list = scene.def.is_map and S.Map.people(scene) or {}
      if not busy then
        for _, set in ipairs({ S.spots(scene), list }) do
          for _, s in ipairs(set) do
            if s.shown and S.acts(s.def) then
              local x, y, w, h = place_of(scene, s)
              if x + w > 0 and x < WIDE and y + h > 0 and y < HIGH and target(scene, x, y, w, h, function() S.reach(scene, s) end) then hot = hot or s end
            end
          end
        end
      end
      -- With nothing pointed at, the thing he stands by, and the key that uses it.
      local near = not busy and not hot and scene.def.is_map and S.Map.near(scene)
      if near and near.def.name then
        local x, y, w, h = place_of(scene, near)
        strip("E   " .. u.shown(near.def.name), x + w / 2, y > 60 and y - 34 or y + h + 8, near.locked and u.colors.dim or u.colors.link)
      end
      for _, s in ipairs(S.spots(scene)) do
        if s.shown and s.def.label and s.def.name and s ~= hot and s ~= near then
          local x, y, w, h = place_of(scene, s)
          if x + w > 0 and x < WIDE and y + h > 0 and y < HIGH then
            strip(s.def.name, x + w / 2, y + h + 4, s.locked and u.colors.dim or u.colors.text)
          end
        end
      end
      if hot then
        if not hot.person then outline(scene, hot) end
        word(scene, hot)
      end
      scene.hot = hot
    end

    local function draw_words(scene)
      local u = U()
      for who, w in pairs(scene.words or {}) do
        local x, y = WIDE / 2, 600
        if who ~= "screen" then
          local px, py, pw = place_of(scene, who)
          x, y = px + pw / 2, py
        end
        local f = u.font(17)
        local tw = min(300, f:getWidth(u.shown(w.text)) + 4)
        local _, lines = f:getWrap(u.shown(w.text), tw)
        local h = #lines * f:getHeight()
        x, y = max(tw / 2 + 12, min(WIDE - tw / 2 - 12, x)), max(h + 20, y - 14)
        g.setColor(0, 0, 0, 0.72)
        g.rectangle("fill", x - tw / 2 - 8, y - h - 6, tw + 16, h + 10, 5)
        u.paragraph(w.text, x - tw / 2, y - h - 2, tw, 17, u.colors.text, "center")
      end
    end

    local function draw_talk(scene)
      local u, t = U(), scene.talk
      local d, last = t.def, t.line >= #t.lines
      local choices = {}
      for _, c in ipairs(last and type(d.choices) == "table" and d.choices or {}) do
        if S.holds(c.when, scene.owner) then choices[#choices + 1] = c end
      end
      local f, w = u.font(20), 760
      local _, lines = f:getWrap(u.shown(tostring(t.lines[t.line])), w - 40)
      local h = 74 + #lines * f:getHeight() + max(1, #choices) * 40
      local x, y = (WIDE - w) / 2, HIGH - h - 26
      u.panel(x, y, w, h)
      u.text(d.name or t.who and t.who.def.name or scene.def.title or "", x + 20, y + 14, w - 40, 20, u.colors.link)
      local cy = u.paragraph(t.lines[t.line], x + 20, y + 42, w - 40, 20) + 14
      if #choices == 0 then button(scene, "GO ON", x + w - 160, cy, 140, 32, function() talk_on(scene) end, "main") end
      for i, c in ipairs(choices) do
        local open = S.holds(c.needs, scene.owner) and S.can_pay(c.price)
        local label = i .. ".  " .. tostring(c.text or "") .. (c.price and "   (" .. S.price_text(c.price) .. ")" or "")
        if button(scene, label, x + 20, cy + (i - 1) * 40, w - 40, 34, function() choose(scene, c) end, not open and "off" or nil) and c.tip then u.tip(c.text, c.tip) end
        if not open and c.locked then u.text(c.locked, x + 30, cy + (i - 1) * 40 + 8, w - 60, 15, u.colors.bad, "right") end
      end
    end

    local ROWS = 7
    local function draw_panel(scene)
      local u, p = U(), scene.panel
      local d = p.def
      local text, items, list = d.text, {}, d.items
      if type(text) == "function" then text = call(scene.owner, "a panel's text", text, scene) end
      if type(list) == "function" then list = call(scene.owner, "a panel's items", list, scene) end
      for i, it in ipairs(type(list) == "table" and list or {}) do if S.holds(it.when, scene.owner) then items[#items + 1] = { i, it } end end
      -- As high as what is in it.
      local w = num(d.w) or 620
      local h = num(d.h)
      if not h then
        local _, lines = u.font(18):getWrap(u.shown(tostring(text or "")), w - 40)
        h = d.draw and 520 or 124 + (text and #lines * u.font(18):getHeight() + 10 or 0) + min(ROWS, #items) * 46
      end
      local x, y = num(d.x) or (WIDE - w) / 2, num(d.y) or (HIGH - h) / 2
      u.panel(x, y, w, h)
      u.text(d.title or "", x + 20, y + 16, w - 40, 26, u.colors.link)
      local cy = y + 56
      if text then cy = u.paragraph(text, x + 20, cy, w - 40, 18, u.colors.label) + 10 end
      if type(d.show) == "string" and _G.QM.Resources then
        local r = _G.QM.Resources
        local v = r.get(nil, d.show)
        if v then u.row((r.find(d.show) or {}).label or d.show, math.floor(v), x + w - 220, y + 20, 200, 18) end
      end
      local pages = max(1, math.ceil(#items / ROWS))
      p.page = max(1, min(pages, p.page))
      for n = 1, ROWS do
        local e = items[(p.page - 1) * ROWS + n]
        if not e then break end
        local i, it = e[1], e[2]
        local some = left(scene, p, i, it)
        local open = some ~= 0 and S.holds(it.needs, scene.owner) and S.can_pay(it.price)
        local price = it.price and S.price_text(it.price) or ""
        local note = some == 0 and (it.sold or "None left") or price
        if some and some > 0 then note = price ~= "" and price .. "   " .. some .. " left" or some .. " left" end
        local iy = cy + (n - 1) * 46
        local at = { x + 20, iy, w - 40, 40 }
        local state = not (open and S.acts(it)) and "off" or nil
        if button(scene, "", at[1], at[2], at[3], at[4], function() take(scene, p, i, it) end, state) or u.inside(at[1], at[2], at[3], at[4]) then
          if it.text or not open and it.locked then u.tip(it.name, not open and it.locked or it.text, nil, at) end
        end
        u.text(it.name or "", at[1] + 14, iy + 9, w - 260, 19, state and u.colors.dim or u.colors.text)
        u.text(note, at[1] + w - 260, iy + 10, 206, 17, u.colors.label, "right")
      end
      if type(d.draw) == "function" then
        g.push("all")
        call(scene.owner, "a panel's draw", d.draw, x + 20, cy, w - 40, y + h - 60 - cy, scene)
        g.pop()
      end
      if pages > 1 then
        button(scene, "<", x + 20, y + h - 48, 40, 32, function() p.page = p.page - 1 end, p.page == 1 and "off" or nil)
        u.text(p.page .. " / " .. pages, x + 66, y + h - 42, 60, 17, u.colors.label, "center")
        button(scene, ">", x + 132, y + h - 48, 40, 32, function() p.page = p.page + 1 end, p.page == pages and "off" or nil)
      end
      button(scene, "CLOSE", x + w - 150, y + h - 48, 130, 32, S.hush)
    end

    local function draw_scene(scene, top)
      local u, d = U(), scene.def
      scene.focus = {}
      if d.is_map then
        S.Map.draw(scene)
      else
        if d.overlay then
          if d.pause ~= false or d.dim then
            g.setColor(0, 0, 0, num(d.dim) or 0.6)
            g.rectangle("fill", 0, 0, WIDE, HIGH)
          end
        else
          g.setColor(0, 0, 0)
          g.rectangle("fill", 0, 0, WIDE, HIGH)
        end
        layers(scene, scene.cam, 1)
      end
      if ghost and top then return end
      local busy = scene.talk ~= nil or scene.panel ~= nil
      if busy then u.behind(draw_spots, scene, true) else draw_spots(scene, false) end
      if type(d.draw) == "function" and not broken[d.draw] then
        g.push("all")
        g.setColor(1, 1, 1)
        local function run() call(scene.owner, scene.id .. "'s draw", d.draw, scene, WIDE, HIGH) end
        if busy then u.behind(run) else run() end
        g.pop()
      end
      if d.title and not (d.is_map and scene.age > 5) then
        u.text(d.title, 42, 28, 700, 30, { 0, 0, 0 })
        u.text(d.title, 40, 26, 700, 30, u.colors.text)
      end
      draw_words(scene)
      if not d.is_map and d.back ~= false then
        local label = #live.list > 1 and "BACK" or live.battle and "CLOSE" or "MAIN MENU"
        local step = #live.list > 1 and S.back or live.battle and S.close or S.leave
        g.setColor(0, 0, 0, 0.62)
        g.rectangle("fill", u.L - 14, 668, u.font(25):getWidth(u.shown(label)) + 28, u.font(25):getHeight() + 10, 4)
        local _, bx, bw = u.link(label, u.L, 673, "left", { run = function() step() end })
        if not busy then target(scene, bx, 668, bw, 40, function() step() end) end
      end
      if busy then
        -- What is behind takes no clicks: they are the box's.
        u.cover(0)
        if scene.panel then draw_panel(scene) else draw_talk(scene) end
      end
    end

    -- One picture out of another: the thing both have goes from its place in the one to its place in the
    -- other, and the pictures with it, while the new one comes in over the old.
    local GHOST = 0.9
    local function draw_ghost(scene)
      local old, k = ghost.scene, smooth(ghost.t / GHOST)
      local into = S.spot(ghost.into, scene)
      local a, b = S.bounds(ghost.spot), S.bounds(into)
      if not (a and b and scene.cam) then ghost = nil return end
      local z = ghost.zoom
      local function screen(box, x, y, zoom)
        return WIDE / 2 + ((box[1] + box[3]) / 2 - x) * zoom, HIGH / 2 + ((box[2] + box[4]) / 2 - y) * zoom, max(1, box[3] - box[1]) * zoom
      end
      local ax, ay, aw = screen(a, z[1], z[2], z[3])
      local bx, by, bw = screen(b, scene.cam.x, scene.cam.y, scene.cam.zoom)
      local x, y, w = ax + (bx - ax) * k, ay + (by - ay) * k, aw * (bw / aw) ^ k
      local function cam_for(box)
        local zoom = w / max(1, box[3] - box[1])
        return { zoom = zoom, x = (box[1] + box[3]) / 2 - (x - WIDE / 2) / zoom, y = (box[2] + box[4]) / 2 - (y - HIGH / 2) / zoom }
      end
      g.setColor(0, 0, 0)
      g.rectangle("fill", 0, 0, WIDE, HIGH)
      layers(old, cam_for(a), 1)
      g.setColor(0, 0, 0, k)
      g.rectangle("fill", 0, 0, WIDE, HIGH)
      layers(scene, cam_for(b), k)
    end

    local function draw_all()
      if not live then return end
      local top, _, from = S.current(), base()
      if live.battle then from = from or 1 end
      if ghost then draw_ghost(top) if ghost then return end end
      for i = from or 1, #live.list do
        if i < #live.list then U().behind(draw_scene, live.list[i]) U().cover(0) else draw_scene(top, true) end
      end
      if fade then
        g.setColor(0, 0, 0, smooth(fade))
        g.rectangle("fill", 0, 0, WIDE, HIGH)
      end
    end

    -- ---- the mouse, the wheel and the keys --------------------------------------------------
    --- Goes to a thing and uses it, or uses it from here.
    function S.reach(scene, what)
      if scene.def.is_map then return S.Map.walk_to(scene, what) end
      return S.use(what)
    end
    local function asks(scene, what, ...)
      return type(scene.def.input) == "function" and call(scene.owner, scene.id .. "'s input", scene.def.input, scene, what, ...) == true
    end
    local dragged
    local function press(x, y, b)
      local scene = S.current()
      if not scene then return nil end
      -- Beside a menu that leaves the battle running, the click is the battle's.
      if live.battle and not S.frozen() and not (scene.talk or scene.panel) and not under(scene, x, y) then return nil end
      if S.home and S.Map.orders() and not (scene.talk or scene.panel) and not under(scene, x, y) then return nil end
      dragged = { x = x, y = y, b = b, far = false }
      asks(scene, "press", x, y, b)
      return true
    end
    local function release(x, y, b)
      local scene, d = S.current(), dragged
      dragged = nil
      if not scene or not d then return nil end
      if ghost then return true end
      if asks(scene, "release", x, y, b) or d.far then return true end
      if scene.panel then return true end
      if scene.talk then if b == 1 and #scene.focus == 1 then talk_on(scene) end return true end
      local what = under(scene, x, y)
      if b == 1 and what and S.acts(what.def) then S.reach(scene, what)
      elseif scene.def.is_map then S.Map.click(scene, x, y, b) end
      return true
    end
    local function wheel(_, dy)
      local scene = S.current()
      if not scene or (dy or 0) == 0 then return false end
      if asks(scene, "wheel", dy) then return true end
      if scene.panel then scene.panel.page = scene.panel.page - (dy > 0 and 1 or -1) return true end
      local c = type(scene.def.camera) == "table" and scene.def.camera or {}
      if scene.def.is_map then return false end
      if c.wheel == false or scene.talk or ghost then return true end
      -- Towards the pointer: what is under it stays there.
      local mx, my = love.mouse.getPosition()
      local to = scene.glide and scene.glide.to.zoom or scene.cam.zoom
      to = max(scene.least, min(scene.most, to * 1.25 ^ dy))
      local x, y = to_world(scene, mx, my)
      S.look(x - (mx - WIDE / 2) / to, y - (my - HIGH / 2) / to, to, 0.25)
      return true
    end
    local function step(scene, by)
      local n = #scene.focus
      if n == 0 then return end
      scene.focus_at = scene.focus_at and (scene.focus_at - 1 + by) % n + 1 or by > 0 and 1 or n
      scene.keyed = true
    end
    local function key(k)
      local scene = S.current()
      if not scene then return false end
      if asks(scene, "key", k) then return true end
      local busy = scene.talk or scene.panel
      if k == "escape" then
        if S.hush() then return true end
        -- On a map the game's own pause menu, with its options and the way out.
        if scene.def.is_map then return false end
        if #live.list > 1 then S.back() return true end
        if live.battle then S.close() return true end
        if scene.def.back ~= false then S.leave() end
        return true
      end
      if S.home and not scene.def.overlay and not busy and S.Map.key(scene, k) then return true end
      if k == "tab" then step(scene, love.keyboard.isDown("lshift", "rshift") and -1 or 1) return true end
      if busy or not scene.def.is_map then
        if k == "down" or k == "right" and not busy then step(scene, 1) return true end
        if k == "up" or k == "left" and not busy then step(scene, -1) return true end
        if k == "pageup" or k == "pagedown" then wheel(0, k == "pageup" and 1 or -1) return true end
      end
      if not scene.def.is_map and (k == "+" or k == "=" or k == "kp+" or k == "-" or k == "kp-") then
        S.look(nil, nil, scene.cam.zoom * (k:find("-", 1, true) and 0.7 or 1.4), 0.4)
        return true
      end
      local n = tonumber(k) or tonumber(k:match("^kp(%d)$"))
      if scene.talk and n and scene.focus[n] then scene.focus[n][5]() return true end
      if k == "return" or k == "kpenter" or k == "space" then
        local f = scene.focus[scene.focus_at or 0]
        if not f and scene.talk and #scene.focus == 1 then f = scene.focus[1] end
        if f then f[5]() return true end
      end
      -- Over a battle that runs on, the battle's keys are its own.
      return not (live.battle and not S.frozen()) and not S.home
    end

    -- ---- once a frame -----------------------------------------------------------------------
    local since = 0
    local function update(dt)
      if not live then return end
      for _, s in ipairs(live.list) do s.age = s.age + dt end
      if ghost then
        ghost.t = ghost.t + dt
        if ghost.t >= GHOST then ghost = nil end
      end
      if fade then fade = fade - dt / 0.45 if fade <= 0 then fade = nil end end
      local top, under_all = S.current(), base()
      since = since + dt
      if S.stale or since > 0.25 then
        since, S.stale = 0, false
        for _, s in ipairs(live.list) do refresh(s) end
        play()
      end
      for _, s in ipairs(live.list) do
        for who, w in pairs(s.words or {}) do
          w.left = w.left - dt
          if w.left <= 0 then s.words[who] = nil end
        end
      end
      if top.glide then glide(top, dt) end
      if top.cam and not ghost and not (top.talk or top.panel) then
        local c = type(top.def.camera) == "table" and top.def.camera or {}
        if c.pan ~= false then
          local down = love.keyboard.isDown
          local dx, dy = (down("d") and 1 or 0) - (down("a") and 1 or 0), (down("s") and 1 or 0) - (down("w") and 1 or 0)
          if dx ~= 0 or dy ~= 0 then
            top.glide = nil
            top.cam.x, top.cam.y = top.cam.x + dx * 700 * dt / top.cam.zoom, top.cam.y + dy * 700 * dt / top.cam.zoom
            clamp(top)
          end
          if dragged then
            local x, y = love.mouse.getPosition()
            if abs(x - dragged.x) + abs(y - dragged.y) > 12 then dragged.far = true end
            if dragged.far then
              top.glide = nil
              top.cam.x, top.cam.y = top.cam.x - (x - (dragged.lx or dragged.x)) / top.cam.zoom, top.cam.y - (y - (dragged.ly or dragged.y)) / top.cam.zoom
              clamp(top)
            end
            dragged.lx, dragged.ly = x, y
          end
        end
      end
      -- The one below runs on under an overlay that lets it.
      for _, s in ipairs(live.list) do
        if s == top or s == under_all and not S.frozen() then call(s.owner, s.id .. "'s update", s.def.update, s, dt) end
        if not live then return end
      end
    end

    -- Between battles: scenes that were left for something else, those that stand in for the briefing,
    -- and the way back from a battle.
    local function menus()
      local p, page = player, G("menuPage")
      -- The game (or a mod) went somewhere else: another profile, another page.
      local moved = S.home and p ~= S.Map.profile
      if moved then S.Map.lost() end
      if live and (moved or live.profile ~= S.career() or not live.battle and not S.home and page ~= S.PAGE) then
        live, ghost, fade = nil, nil, nil
        forget_music()
      end
      if live or type(p) ~= "table" or p.gameState == 0 then return end
      if page == 1 then passed = false end
      local st = type(p.qmScenes) == "table" and p.qmScenes
      if st and type(st.battle) == "table" and st.battle.result and (page == 1 or page == 6) then return S.battle_over(st.battle.result) end
      if page ~= 6 or passed or p.gameType ~= 0 or p.mazocore then return end
      for _, id in ipairs(S.order) do
        local d = S.defs[id]
        if d.before == "briefing" and S.holds(d.when, d.owner) then return S.start(id) end
      end
    end

    -- ---- in the game ------------------------------------------------------------------------
    function S.install()
      if S.installed or not S.ready or #S.order == 0 or type(G("runTime1")) ~= "function" then return end
      S.installed = true
      local wrap = G("__qm_wrap") or function(name, change) _G[name] = change(_G[name]) end
      U().replace("qm", S.VIEW, draw_all, { press = press, release = release, wheel = wheel, key = key })
      wrap("runTime1", function(game) return function(dt, ...)
        game(dt, ...)
        menus()
        update(dt)
      end end)
      wrap("runTime0", function(game) return function(dt, ...)
        if live then menus() end
        if S.frozen() then return update(dt) end
        if S.home then S.Map.before(dt) end
        game(dt, ...)
        if S.home then S.Map.after(dt) end
        update(dt)
      end end)
      wrap("buttonEngine", function(game) return function(...)
        if S.frozen() or S.home and not S.Map.orders() then
          buttons, mouseOverText, mnb2MouseOver, contextualText, mouseOverId, mouseOverId2 = {}, "", "", "", -99, -99
          return
        end
        game(...)
        if S.home then S.Map.only_men() end
      end end)
      wrap("drawState0", function(game) return function(...)
        game(...)
        if S.page() then U().stand_in(S.VIEW, function() end) end
      end end)
      -- The game's own watch over a battle stands still with it.
      local services = package.loaded["includes/sessionServices"]
      if type(services) == "table" and type(services.update) == "function" then
        local game = services.update
        services.update = function(...)
          local was = pause
          if S.frozen() then pause = 2 end
          game(...)
          pause = was
        end
      end
      -- Leaving a map scene by the pause menu, and every save: the career's, never the scene's own.
      wrap("pause_optionButton", function(game) return function(...)
        if S.home then S.leave() end
        return game(...)
      end end)
      local files = package.loaded["includes/profileStore"]
      if type(files) == "table" and type(files.save) == "function" then
        local game = files.save
        files.save = function(slot, profile, ...)
          if S.home and profile == player then slot, profile = S.home.gameType == 1 and "saveMNB2.lua" or "saveMNB3.lua", S.home end
          return saving(game, slot, profile, ...)
        end
      end
      local E = _G.QM.Events
      if E and E.on then
        local function result(outcome) return function(how)
          local st = type(player) == "table" and type(player.qmScenes) == "table" and player.qmScenes
          if st and type(st.battle) == "table" then st.battle.result = { outcome = outcome, how = how } end
        end end
        E.on("battle_won", result("won"), "qm:scenes")
        E.on("battle_lost", result("lost"), "qm:scenes")
      end
      S.Map.install(wrap)
    end
    --- main.lua has run: the game's functions are all there.
    S.start_up = function() S.ready = true S.install() end
  end
end
