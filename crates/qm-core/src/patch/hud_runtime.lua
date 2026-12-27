-- QuarterMaster: the battle's screen (QM.Hud, feature hud)
-- A mod hides pieces of the game's interface and puts its own in their place: buttons with
-- prices, cooldowns, menus and targets, portraits, things to click on the map, panels.
-- Ids are "<mod id>:<name>": the part before the colon is the owner. Another call with the same
-- id changes the keys it gives.
--   QM.Hud.hide(owner, pieces[, where]), show(owner[, pieces]), hidden(piece)   PIECES has them
--   QM.Hud.lines(owner, { hide, except, where } | fn(text, who) | nil)   the game's lines over soldiers
--   QM.Hud.row(id, { x, y, width, align, size, gap })   a place for buttons; "main" is every mod's
--   QM.Hud.button(id, { icon, label, name, text, rows, row, menu, opens, order, key, count, cost,
--       cooldown, uses, target, ability, event, on_click, shown_if, enabled_if, sound, where })
--   QM.Hud.press(id), state(id) -> { cooldown, used }, menu(row, name | nil)
--   QM.Hud.portraits(id, { items, on_click, on_double_click, on_right_click, on_reorder, keys,
--       where, and a row's keys })
--   QM.Hud.aim(owner, target, fn(target | nil)), cancel()
--       target: "spot", "soldier", "vehicle" or { kind, side, reach, radius, from, valid }
--   QM.Hud.clickable(id, { at, radius, text, on_click, enabled_if, where })
--   QM.Hud.ground(owner, { on_click, on_drag, dragging } | nil)
--   QM.Hud.panel(id, { title, w, h, x, y | at, draw, close, pause, frame, wheel, key, on_close }),
--       open(id[, data]), close(id), is_open(id)
--   QM.Hud.remove(id), off(owner)
-- A click on any of it never reaches the game. A mod's functions are asked with the game's
-- buttons, 20 times a second; one that fails is taken out with a line in the log. Cooldowns and
-- uses are in the save (player.qmHud); a new battle starts without them.
-- The hooks in the game's code are in hud.rs, and the camera's, which place the drawing.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Hud then
    local H = {}
    _G.QM.Hud = H
    local floor, min, max = math.floor, math.min, math.max
    local function G(name) return rawget(_G, name) end

    -- The game's pieces a mod can hide, and the labels of their buttons.
    H.PIECES = { "faces", "columns", "abilities", "minimap", "progress", "difficulty", "version", "soldier_card", "vehicle_card" }
    local PIECE_OF = { icon_ = "faces", playerSkill_ = "abilities", miniMap = "minimap", specking_ = "columns", skill_ = "columns",
      perkSelect = "columns", skillSelect = "columns", weaponSelect = "columns", promoSelect = "columns" }
    -- Lines over soldiers by name: how their text begins.
    H.LINES = { obstructed = "Obstructed by ", jam = "jam", bleeding = "bleeding" }
    local off = {}       -- the pieces hidden now
    _G.__qm_hud_off = off

    local function list_of(t) local o = {} for i, v in ipairs(t) do o[v] = i end return o end
    local ROW = list_of({ "x", "y", "width", "align", "size", "gap" })
    local BUTTON = list_of({ "icon", "icon_image", "label", "name", "text", "rows", "row", "menu", "opens", "order", "key", "count", "cost",
      "cooldown", "uses", "target", "ability", "event", "on_click", "shown_if", "enabled_if", "sound", "where" })
    local PORTRAITS = list_of({ "items", "on_click", "on_double_click", "on_right_click", "on_reorder", "keys", "where",
      "x", "y", "width", "align", "size", "gap" })
    local CLICKABLE = list_of({ "at", "radius", "text", "on_click", "enabled_if", "where" })
    local GROUND = list_of({ "on_click", "on_drag", "dragging" })
    local PANEL = list_of({ "title", "w", "h", "x", "y", "at", "draw", "close", "pause", "frame", "wheel", "key", "on_close" })
    local TARGET = list_of({ "kind", "side", "reach", "radius", "from", "valid" })
    local PIECE, KINDS, ALIGN = list_of(H.PIECES), list_of({ "spot", "soldier", "vehicle" }), list_of({ "left", "right", "center" })
    local SIDES = list_of({ "allied", "axis", "any" })

    local function warn(msg, owner)
      if _G.QM.Log then _G.QM.Log.warn("Hud", tostring(msg), nil, owner) else print("[QM][Hud] " .. tostring(msg)) end
    end
    local function game() local p = G("player") return type(p) == "table" and p or nil end
    local function num(v) return type(v) == "number" and v == v and math.abs(v) < math.huge and v or nil end
    local function in_battle() local p = game() return p ~= nil and p.gameState == 0 and G("menuPage") ~= 18 end
    -- In a battle the player sees: not paused, off the boat, the black faded.
    local function live()
      local p = game()
      return in_battle() and G("pause") ~= 1 and p.landed ~= 0 and (num(p.ui_squadLostFade) or 0) < 100
    end
    local function holds(where)
      if where == nil then return true end
      if type(where) == "function" then local ok, v = pcall(where) return ok and v and true or false end
      local W = _G.QM.Where
      return not W or W.check(where) and true or false
    end
    local function owner_of(id) return tostring(id):match("^([^:]+):") or tostring(id) end
    -- A row's or a menu's name; one without a mod's id is the owner's own. "main" is everyone's.
    local function full(name, owner) return (name == "main" or tostring(name):find(":", 1, true)) and name or owner .. ":" .. tostring(name) end

    -- ---- what mods gave ---------------------------------------------------------------------
    local hides, filters, rows, buttons_by, order, folks, targets, grounds, panels = {}, {}, {}, {}, {}, {}, {}, {}, {}
    local menus = {}      -- a row's open menus, the last one shown
    local opened = {}     -- open panels, the last on top
    local aim             -- the target step under way
    local sorted, install, refresh = true, nil, nil

    local function begin()
      local C = _G.QM.Camera
      if not (C and C._feature and C._feature("hud")) then
        if not H.told then H.told = true warn("QM.Hud needs \"hud\" in the mod's qm_features") end
        return false
      end
      H.used = true
      if in_battle() then install() end
      return true
    end
    -- Whether a definition can be taken: its id, its keys, and the numbers and functions in it.
    local function checked(what, id, t, known, fns)
      if type(id) ~= "string" or id == "" or type(t) ~= "table" then
        warn(what .. " needs an id (\"example_mod:name\") and a table")
        return false
      end
      for k in pairs(t) do
        if not known[k] then warn(what .. " " .. id .. ": there is no key " .. tostring(k) .. "; left out", owner_of(id)) end
      end
      for _, k in ipairs(fns or {}) do
        if t[k] ~= nil and t[k] ~= false and type(t[k]) ~= "function" then
          warn(what .. " " .. id .. ": " .. k .. " is a function", owner_of(id))
          return false
        end
      end
      if t.align ~= nil and not ALIGN[t.align] then
        warn(what .. " " .. id .. ": align is \"left\", \"right\" or \"center\"", owner_of(id))
        return false
      end
      return begin()
    end
    -- An entry of a list made or changed. false takes a key away.
    local function put(list, id, t, known)
      local d
      for _, e in ipairs(list) do if e.id == id then d = e end end
      if not d then d = { id = id, owner = owner_of(id) } list[#list + 1] = d end
      for k, v in pairs(t) do if known[k] then d[k] = v ~= false and v or nil end end
      if t.close == false then d.close = false end
      if t.frame == false then d.frame = false end
      return d
    end
    local function drop(list, d) for i = #list, 1, -1 do if list[i] == d then table.remove(list, i) return true end end end
    local function find(list, id) for _, e in ipairs(list) do if e.id == id then return e end end end

    local function forget(d)
      d.gone = true
      if aim and aim.button == d then H.cancel() end
      for _, list in ipairs({ order, folks, targets, grounds, filters, panels }) do drop(list, d) end
      if buttons_by[d.id] == d then buttons_by[d.id] = nil end
      for i = #opened, 1, -1 do if opened[i].panel == d then table.remove(opened, i) end end
    end
    --- Runs a mod's function of `d`. Not ok: it failed, and `d` is gone.
    local function ask(d, key, ...)
      local ok, a, b = pcall(d[key], ...)
      if ok then return true, a, b end
      forget(d)
      warn(d.id .. ": " .. key .. " failed, so it is taken out: " .. tostring(a), d.owner)
      return false
    end

    -- ---- the game's pieces ------------------------------------------------------------------
    local function pieces_now()
      for k in pairs(off) do off[k] = nil end
      if not in_battle() then return end
      for _, h in ipairs(hides) do if not off[h.piece] and holds(h.where) then off[h.piece] = true end end
      -- Classic has no faces, and its number keys are its groups.
      if game().gameType == 1 then off.faces, off.columns, off.abilities = nil, nil, nil end
    end
    function H.hide(owner, pieces, where)
      if type(owner) ~= "string" then warn("hide needs the mod's id and the pieces") return false end
      if not begin() then return false end
      for _, name in ipairs(type(pieces) == "table" and pieces or { pieces }) do
        if PIECE[name] then
          for i = #hides, 1, -1 do if hides[i].owner == owner and hides[i].piece == name and hides[i].where == where then table.remove(hides, i) end end
          hides[#hides + 1] = { owner = owner, piece = name, where = where }
        else warn("hide: there is no piece " .. tostring(name) .. " (" .. table.concat(H.PIECES, ", ") .. ")", owner) end
      end
      pieces_now()
      return true
    end
    function H.show(owner, pieces)
      local these = pieces ~= nil and list_of(type(pieces) == "table" and pieces or { pieces })
      for i = #hides, 1, -1 do
        if hides[i].owner == owner and (not these or these[hides[i].piece]) then table.remove(hides, i) end
      end
      pieces_now()
    end
    function H.hidden(piece) return off[piece] == true end

    -- ---- the game's lines over soldiers -----------------------------------------------------
    local function wrap(name, make)
      if type(G(name)) ~= "function" then return end
      local w = G("__qm_wrap")
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end
    local function line_wanted(who, text)
      for i = #filters, 1, -1 do
        local f = filters[i]
        if f.fn then
          local ok, v = ask(f, "fn", text, who)
          if ok and v == false then return nil end
          if ok and type(v) == "string" then text = v end
        elseif holds(f.where) and not (f.except == "selected" and who.selected and who.selected ~= 0) and not (f.except == "squad" and who.playerControlled == 1) then
          for _, l in ipairs(f.hide) do
            local starts = l == "jam" and G("jamTxt") or H.LINES[l]
            if l == "all" or starts and text:sub(1, #starts) == starts or not starts and text:find(l, 1, true) then return nil end
          end
        end
      end
      return text
    end
    local function add_filter(owner, def)
      if not begin() then return false end
      local f = { id = owner .. ":lines", owner = owner }
      if type(def) == "function" then f.fn = def
      elseif type(def) == "table" and (type(def.hide) == "table" or type(def.hide) == "string") then
        f.hide, f.except, f.where = type(def.hide) == "table" and def.hide or { def.hide }, def.except, def.where
      else warn("lines takes { hide = { ... } } or a function", owner) return false end
      filters[#filters + 1] = f
      return true
    end
    function H.lines(owner, def)
      if type(owner) ~= "string" then warn("lines needs the mod's id") return false end
      for i = #filters, 1, -1 do if filters[i].owner == owner then table.remove(filters, i) end end
      return def == nil or def == false or add_filter(owner, def)
    end

    -- ---- rows and buttons -------------------------------------------------------------------
    function H.row(id, t)
      if not checked("row", id, t, ROW) then return false end
      local r = rows[id] or {}
      rows[id] = r
      for k, v in pairs(t) do if ROW[k] then r[k] = v end end
      return true
    end
    local function target_ok(id, t)
      local kind = type(t) == "table" and t.kind or t
      if not KINDS[kind] then
        warn(id .. ": target is \"spot\", \"soldier\" or \"vehicle\", or a table with one as its kind", owner_of(id))
        return false
      end
      if type(t) == "table" then
        for k in pairs(t) do if not TARGET[k] then warn(id .. ": target has no key " .. tostring(k), owner_of(id)) end end
        if t.side ~= nil and not SIDES[t.side] then warn(id .. ": target.side is \"allied\", \"axis\" or \"any\"", owner_of(id)) return false end
      end
      return true
    end
    local function button_key(id, key, name, press, shown)
      local I = _G.QM.Input
      if not (I and I.registerAction) then return end
      return I.registerAction({ id = "hud:" .. id, name = name, tab = "hud", tabName = "Battle bar", category = owner_of(id),
        default = key, onTrigger = press, when = function() return live() and shown() end })
    end
    local function bind(b)
      if not b.key then return end
      b.action = button_key(b.id, b.key, b.name or b.label or b.id, function() H.press(b.id) end, function() return b.key and b.shown and not b.gone end)
    end
    function H.button(id, t)
      if not checked("button", id, t, BUTTON, { "on_click", "shown_if", "enabled_if" }) then return false end
      if t.target and not target_ok("button " .. id, t.target) then return false end
      local b = put(order, id, t, BUTTON)
      buttons_by[id], sorted = b, false
      H.serial = (H.serial or 0) + 1
      b.serial = b.serial or H.serial
      b.view = b.view or { kind = "button", of = b }
      if t.icon ~= nil then b.icon_told = nil end
      if H.ready then bind(b) end
      return true
    end
    -- An ability of [abilities] or QM.Abilities a button uses: what the button leaves out is its.
    local function ability(b)
      local A = b.ability and _G.QM.Abilities
      local d = A and (A.defs[full(b.ability, b.owner)] or A.defs[b.ability])
      if b.ability and not d and not b.ability_told then
        b.ability_told = true
        warn("button " .. b.id .. ": there is no ability " .. tostring(b.ability) .. " of a mod", b.owner)
      end
      return d, A
    end
    --- A button's cooldown left (seconds) and how often it was used in this battle: a table to read or change.
    function H.state(id)
      local p = game()
      if not p then return { cooldown = 0, used = 0 } end
      if type(p.qmHud) ~= "table" then p.qmHud = {} end
      local s = p.qmHud[id]
      if type(s) ~= "table" then s = { cooldown = 0, used = 0 } p.qmHud[id] = s end
      return s
    end
    local NONE = { cooldown = 0, used = 0 }
    local function peek(id) local p = game() local s = p and type(p.qmHud) == "table" and p.qmHud[id] return type(s) == "table" and s or NONE end

    -- Prices are the commander's (QM.Resources); "tp" is Classic's. One he doesn't keep is no price.
    local function have(name)
      if name == "tp" then return game().gameType == 1 and _G.QM.TP and _G.QM.TP.get() or nil end
      return _G.QM.Resources and _G.QM.Resources.get(nil, name)
    end
    local function label_of(name)
      local R = _G.QM.Resources
      local r = R and R.find(name)
      return name == "tp" and "TP" or r and r.label or tostring(name)
    end
    local function short(cost)
      for name, n in pairs(cost or {}) do
        local v = have(name)
        if v ~= nil and v < (tonumber(n) or 0) then return name end
      end
    end
    local function pay(cost)
      for name, n in pairs(cost or {}) do
        n = tonumber(n) or 0
        if name == "tp" and have(name) then
          local R, p = G("BattleRecords"), game()
          p.tp = type(R) == "table" and R.spend and R.spend(p, n) or max(0, (tonumber(p.tp) or 0) - n)
        elseif _G.QM.Resources then _G.QM.Resources.give(nil, name, -n) end
      end
    end
    local function sound(name)
      local s = G(name)
      if s and s.clone then s:clone():play() end
    end
    local function refuse(why)
      if type(why) == "string" and type(G("anounceStuff")) == "function" then anounceStuff(why) end
      sound("poop")
      return false
    end

    -- What a button shows now, or nil when it isn't there.
    local function look(b)
      local v = b.view
      if not holds(b.where) then return nil end
      if b.shown_if then
        local ok, yes = ask(b, "shown_if")
        if not (ok and yes) then return nil end
      end
      local d, A = ability(b)
      local s = peek(b.id)
      v.image = b.icon_image or type(b.icon) ~= "string" and b.icon or b.icon and G(b.icon) or d and A._image_of(d) or nil
      if type(b.icon) == "string" and not v.image and not b.icon_told then
        b.icon_told = true
        warn("button " .. b.id .. ": there is no image " .. b.icon, b.owner)
      end
      v.name, v.text = b.name or b.label or d and d.name, b.text or d and d.text
      v.cost = b.cost or d and d.cost
      v.whole = tonumber(b.cooldown) or d and (tonumber(d.cooldown) or A.COOLDOWN) or 0
      v.wait = s.cooldown
      local uses = tonumber(b.uses) or d and tonumber(d.uses)
      v.left = uses and max(0, uses - s.used)
      v.why, v.short = nil, short(v.cost)
      if v.left == 0 then v.why = "None left this battle"
      elseif v.short then v.why = label_of(v.short) .. " too low" end
      if b.enabled_if then
        local ok, yes, why = ask(b, "enabled_if")
        if not ok then return nil end
        if not yes then v.why = type(why) == "string" and why or v.why or "" end
      end
      v.price = nil
      for name, n in pairs(v.cost or {}) do if have(name) then v.price = (v.price and v.price .. " " or "") .. tostring(n) end end
      v.count = b.count
      if type(v.count) == "function" then
        local ok, n = ask(b, "count")
        if not ok then return nil end
        v.count = n
      end
      local act = b.key and b.action
      v.key = act and act.primaryKey and tostring(act.primaryKey):upper() or nil
      return v
    end

    local function do_it(b, v, target)
      local d, A = ability(b)
      if b.on_click then
        local ok, r = ask(b, "on_click", target, b.id)
        if not ok then return false end
        if r == false then return refuse() end
      end
      if d then
        local ok, r = pcall(A._run, d, target and target.x, target and target.y)
        if not ok then warn("button " .. b.id .. ": its ability failed: " .. tostring(r), b.owner) end
        if not (ok and r) then return refuse(type(d.heal) == "table" and "No one to heal there" or nil) end
        if d.announce and type(G("anounceStuff")) == "function" then anounceStuff(d.announce) end
      end
      if b.event and _G.QM.Events then _G.QM.Events.emit(b.event, target, b.id) end
      if b.opens then H.menu(b.now_in or b.row or "main", full(b.opens, b.owner)) end
      pay(v.cost)
      if v.whole > 0 or v.left then
        local s = H.state(b.id)
        s.cooldown, s.used = v.whole, s.used + 1
      end
      sound(b.sound or d and (d.sound or "buffSound") or "perkClick")
      return true
    end
    --- As a click on the button: false when it is refused.
    function H.press(id)
      local b = buttons_by[id]
      if not b or not live() then return false end
      if aim and aim.button == b then H.cancel() return true end
      local v = look(b)
      if not v then return false end
      if v.why then return refuse(v.why ~= "" and v.why or nil) end
      if v.wait > 0 then return refuse(type(G("timerTxt")) == "string" and timerTxt or nil) end
      local d, A = ability(b)
      local target = b.target or d and A._needs_click(d) and "spot"
      if not target then return do_it(b, v) end
      local ok = H.aim(b.id, target, function(t)
        if not t then return end
        v = buttons_by[id] == b and look(b)
        if v and not v.why then do_it(b, v, t) end
      end)
      if ok then aim.button = b sound("perkClick") end
      return ok
    end
    --- Opens a menu in a row, over what it shows; nil closes them all.
    function H.menu(row, name)
      menus[row] = menus[row] or {}
      if name then menus[row][#menus[row] + 1] = name else menus[row] = nil end
      if H.used and in_battle() then refresh() end
    end

    -- ---- portraits --------------------------------------------------------------------------
    local pick
    -- 1 to 9 for the portraits in their order.
    local function bind_all(p)
      if not p.keys or p.keyed then return end
      p.keyed = true
      for i = 1, 9 do
        button_key(p.id .. ":" .. i, tostring(i), "Portrait " .. i, function() pick(p, i) end, function() return p.keys and p.shown and i <= p.n and not p.gone end)
      end
    end
    function H.portraits(id, t)
      if not checked("portraits", id, t, PORTRAITS, { "on_click", "on_double_click", "on_right_click", "on_reorder" }) then return false end
      local p = put(folks, id, t, PORTRAITS)
      if type(p.items) ~= "table" and type(p.items) ~= "function" then
        warn("portraits " .. id .. ": items is a list, or a function that returns one", p.owner)
        forget(p)
        return false
      end
      p.views = p.views or {}
      if H.ready then bind_all(p) end
      return true
    end
    -- A click, or the second within a third of a second.
    pick = function(p, i)
      local item = p.views[i] and p.views[i].item
      local now = love.timer and love.timer.getTime() or 0
      local twice = p.last == item and now - (p.last_at or -1) < 0.35
      p.last, p.last_at = item, now
      local key = twice and p.on_double_click and "on_double_click" or "on_click"
      if item and p[key] then ask(p, key, item, i) end
    end

    -- ---- layout -----------------------------------------------------------------------------
    local function measure(r)
      local size = r.size or 44
      local w, h = tonumber(size) or type(size) == "table" and tonumber(size[1]) or 44, tonumber(size) or type(size) == "table" and tonumber(size[2]) or 44
      return w, h, num(r.gap) or 6
    end
    -- Cells from the row's first place, wrapping away from the nearer edge of the screen.
    local function lay(views, n, r, x, y, align, width)
      local w, h, gap = measure(r)
      x, y, align, width = num(r.x) or x, num(r.y) or y, r.align or align, num(r.width) or width
      local per, up = max(1, floor((width + gap) / (w + gap))), y > 360 and -1 or 1
      for i = 1, n do
        local v, line, k = views[i], floor((i - 1) / per), (i - 1) % per
        v.w, v.h, v.y = w, h, y + up * line * (h + gap)
        if align == "right" then v.x = x - w - k * (w + gap)
        elseif align == "center" then v.x = floor(x - (min(per, n - line * per) * (w + gap) - gap) / 2) + k * (w + gap)
        else v.x = x + k * (w + gap) end
      end
      return floor((n - 1) / per) + 1, h + gap
    end
    local FACE = { "eyes", "nose", "hair", "mouth" }
    local function look_at(p, i, item)
      local v = p.views[i]
      if not v then v = { kind = "item", of = p, i = i, face = {} } p.views[i] = v end
      local s = item.soldier
      v.item = item
      v.image = type(item.image) == "string" and G(item.image) or type(item.image) ~= "string" and item.image or nil
      v.has_face = not v.image and s ~= nil
      if v.has_face then for k, part in ipairs(FACE) do v.face[k] = G("face_" .. part .. tostring(s[part])) end end
      v.dead = s and s.dead == 1
      v.health = tonumber(item.health) or s and (tonumber(s.health) or 0) / max(1, tonumber(s.maxHealth) or 100) or nil
      v.name, v.text, v.count = item.name or s and s.name, item.text, item.number
      v.selected, v.warning = item.selected, item.warning
      return v
    end

    local shown_rows = {}
    refresh = function()
      pieces_now()
      if not sorted then
        sorted = true
        table.sort(order, function(a, b)
          local x, y = tonumber(a.order) or 0, tonumber(b.order) or 0
          if x ~= y then return x < y end
          return a.serial < b.serial
        end)
      end
      for _, r in pairs(shown_rows) do r.n = 0 end
      -- A copy: a function that fails takes its button out of the list.
      local all = {}
      for i, b in ipairs(order) do all[i] = b b.shown, b.now_in = false, nil end
      for _, b in ipairs(all) do
        local into
        if b.menu then
          local name = full(b.menu, b.owner)
          for row, stack in pairs(menus) do if stack[#stack] == name then into = row end end
        else
          into = full(b.row or "main", b.owner)
          if menus[into] and #menus[into] > 0 then into = nil end
        end
        local v = into and look(b)
        if v then
          local r = shown_rows[into] or { n = 0, views = {} }
          shown_rows[into] = r
          r.n = r.n + 1
          r.views[r.n], b.shown, b.now_in = v, true, into
        end
      end
      local p = game()
      -- Where the game's own bar stands, a mod's default places are above it.
      local bar = p.gameType == 1 or p.mazocore or not off.abilities
      for name, stack in pairs(menus) do
        local r = shown_rows[name] or { n = 0, views = {} }
        shown_rows[name] = r
        r.back = r.back or { kind = "back", row = name, name = "Back", label = "Back" }
        if #stack > 0 then r.n = r.n + 1 r.views[r.n] = r.back end
      end
      for name, r in pairs(shown_rows) do
        if r.n > 0 then lay(r.views, r.n, rows[name] or {}, 1184, bar and 608 or 664, "right", 560) end
      end
      -- The commander's resources are drawn above the default place.
      local main = shown_rows.main
      H._top = main and main.n > 0 and not rows.main and main.views[main.n].y or nil
      local y = (p.gameType == 1 or off.faces) and 664 or 600
      all = {}
      for i, f in ipairs(folks) do all[i] = f end
      for _, f in ipairs(all) do
        f.shown, f.n = holds(f.where), 0
        local list = f.items
        if f.shown and type(list) == "function" then
          local ok, got = ask(f, "items")
          list = ok and type(got) == "table" and got or {}
        end
        if f.shown and not f.gone then
          for i, item in ipairs(list) do f.n = i look_at(f, i, item) end
          if f.n > 0 then
            local lines, high = lay(f.views, f.n, f, 60, y, "left", 460)
            if not f.y then y = y - lines * high end
          end
        end
      end
      for _, c in ipairs(targets) do c.stale = true end
    end

    -- ---- targets ----------------------------------------------------------------------------
    local function alive(d) return (tonumber(d.dead) or 0) == 0 and (tonumber(d.health) or 0) > 0 end
    -- What the player sees of a soldier or vehicle: his own side, and the enemy once spotted.
    local function seen(d) return alive(d) and (d.faction ~= "axis" or (tonumber(d.flagged) or 0) > 0) end
    local function nearest(list, x, y, reach, side)
      local best, far
      for _, d in ipairs(type(list) == "table" and list or {}) do
        if num(d.x) and num(d.y) and (not side or side == "any" or d.faction == side) and seen(d) then
          local r = (d.x - x) ^ 2 + (d.y - y) ^ 2
          if r <= reach * reach and (not far or r < far) then best, far = d, r end
        end
      end
      return best
    end
    -- Who the reach is measured from: the selected soldiers, or the squad.
    local function from(a)
      local got = a.spec.from
      if type(got) == "function" then
        local ok, list = pcall(got)
        if not ok then
          a.spec.from = nil
          warn(a.owner .. ": target.from failed: " .. tostring(list), a.owner)
        end
        got = ok and list or nil
      end
      if type(got) == "table" then return got.x and { got } or got end
      local own, picked = {}, {}
      for _, d in ipairs(game().deployedTroops or {}) do
        if d.faction == "allied" and d.playerControlled == 1 and alive(d) then
          own[#own + 1] = d
          if d.selected and d.selected ~= 0 then picked[#picked + 1] = d end
        end
      end
      return #picked > 0 and picked or own
    end
    -- What the pointer is on for a target step, and why it won't do.
    local function pointed(a, sources)
      local _, _, x, y = _G.QM.Camera.mouse()
      local s, p = a.spec, game()
      local t, why = { x = x, y = y }, nil
      if s.kind == "soldier" then
        t.soldier = nearest(p.deployedTroops, x, y, 24, s.side)
        if t.soldier then t.x, t.y = t.soldier.x, t.soldier.y else why = "No one there" end
      elseif s.kind == "vehicle" then
        t.vehicle = nearest(p.deployedVehicles, x, y, 60, s.side)
        if t.vehicle then t.x, t.y = t.vehicle.x, t.vehicle.y else why = "No vehicle there" end
      end
      if not why and num(s.reach) then
        why = "Too far"
        for _, d in ipairs(sources) do if (d.x - t.x) ^ 2 + (d.y - t.y) ^ 2 <= s.reach ^ 2 then why = nil break end end
      end
      if not why and s.valid then
        local ok, yes, reason = pcall(s.valid, t)
        if not ok then
          warn(a.owner .. ": target.valid failed: " .. tostring(yes), a.owner)
          s.valid = nil
        elseif not yes then why = type(reason) == "string" and reason or "" end
      end
      return t, why
    end
    local function finish(t)
      local a = aim
      aim = nil
      if G("mousePrompt") == a.prompt then mousePrompt = 0 end
      mousePromptLock = 0
      local ok, err = pcall(a.fn, t)
      if not ok then warn(a.owner .. ": the target's function failed: " .. tostring(err), a.owner) end
    end
    --- The next click picks a target; fn gets { x, y, soldier, vehicle }, or nil when it is called off.
    function H.aim(owner, target, fn)
      if type(owner) ~= "string" or type(fn) ~= "function" or not target_ok(tostring(owner), target) then return false end
      local O = _G.QM.Ordnance
      if not begin() or not live() or not (O and O.claimPrompt) then return false end
      H.cancel()
      local spec = {}
      for k, v in pairs(type(target) == "table" and target or { kind = target }) do spec[k] = v end
      -- The game's own number for a click that is waited for: it draws its pointer, and an order
      -- of the game's that wants a click ends this one.
      H.prompt = H.prompt or O.claimPrompt({ id = "qm:hud", kind = "ability" })
      aim = { owner = owner, spec = spec, fn = fn, prompt = H.prompt }
      mousePrompt, mousePromptLock = H.prompt, 1
      return true
    end
    function H.cancel() if aim then finish(nil) end end

    -- ---- things on the map ------------------------------------------------------------------
    function H.clickable(id, t)
      if not checked("clickable", id, t, CLICKABLE, { "on_click", "enabled_if" }) then return false end
      local c = put(targets, id, t, CLICKABLE)
      if type(c.at) ~= "table" and type(c.at) ~= "function" then
        warn("clickable " .. id .. ": at is a soldier, a vehicle, an object, { x, y } or a function that returns one or a list", c.owner)
        forget(c)
        return false
      end
      c.list, c.stale = {}, true
      return true
    end
    local function spot_of(e) if type(e) ~= "table" then return end return num(e.x) or num(e[1]), num(e.y) or num(e[2]) end
    local function things(c)
      if not c.stale then return c.list end
      c.stale, c.list = false, {}
      if not holds(c.where) then return c.list end
      if c.enabled_if then local ok, yes = ask(c, "enabled_if") if not (ok and yes) then return c.list end end
      local at = c.at
      if type(at) == "function" then
        local ok, got = ask(c, "at")
        at = ok and got or nil
      end
      if type(at) == "table" then c.list = spot_of(at) and { at } or at end
      return c.list
    end
    local function clickable_at(x, y)
      local best, thing, far
      for i = #targets, 1, -1 do
        local c = targets[i]
        for _, e in ipairs(c and things(c) or {}) do
          local ex, ey = spot_of(e)
          local r = num(c.radius) or type(e) == "table" and e.callSign and 45 or 20
          local d = ex and ey and (ex - x) ^ 2 + (ey - y) ^ 2
          if d and d <= r * r and (not far or d < far) then best, thing, far = c, e, d end
        end
      end
      return best, thing
    end
    function H.ground(owner, t)
      if type(owner) ~= "string" then warn("ground needs the mod's id") return false end
      local id = owner .. ":ground"
      local was = find(grounds, id)
      if was then forget(was) end
      if t == nil or t == false then return true end
      if not checked("ground", id, t, GROUND, { "on_click", "on_drag", "dragging" }) then return false end
      put(grounds, id, t, GROUND)
      return true
    end

    -- ---- panels -----------------------------------------------------------------------------
    function H.panel(id, t)
      if not checked("panel", id, t, PANEL, { "draw", "wheel", "key", "on_close" }) then return false end
      local p = put(panels, id, t, PANEL)
      if type(p.draw) ~= "function" then warn("panel " .. id .. " needs draw, a function", p.owner) forget(p) return false end
      return true
    end
    local function frozen() for _, o in ipairs(opened) do if o.panel.pause then return true end end return false end
    function H.is_open(id) for _, o in ipairs(opened) do if o.panel.id == id then return true end end return false end
    function H.close(id)
      for i = #opened, 1, -1 do
        local p = opened[i].panel
        if p.id == id then
          local data = opened[i].data
          table.remove(opened, i)
          if p.on_close then ask(p, "on_close", data) end
          return true
        end
      end
      return false
    end
    function H.open(id, data)
      local p = find(panels, id)
      if not p then warn("open: there is no panel " .. tostring(id), owner_of(id)) return false end
      if not in_battle() then return false end
      for i = #opened, 1, -1 do if opened[i].panel == p then table.remove(opened, i) end end
      local was = frozen()
      opened[#opened + 1] = { panel = p, data = data }
      -- As the game's pause does: the engines' loops stop until the next step of the battle.
      if p.pause and not was and type(G("vehicleSound")) == "function" then
        local stop = G("pause")
        pause = 1
        for _, v in ipairs(game().deployedVehicles or {}) do pcall(vehicleSound, v) end
        pause = stop
      end
      return true
    end

    -- ---- taking away ------------------------------------------------------------------------
    function H.remove(id)
      local gone = rows[id] ~= nil
      rows[id] = nil
      H.close(id)
      for _, list in ipairs({ order, folks, targets, panels }) do
        local d = find(list, id)
        if d then forget(d) gone = true end
      end
      return gone
    end
    function H.off(owner)
      H.show(owner)
      H.lines(owner)
      H.ground(owner)
      if aim and owner_of(aim.owner) == owner then H.cancel() end
      for id in pairs(rows) do if owner_of(id) == owner then rows[id] = nil end end
      for _, list in ipairs({ order, folks, targets, panels }) do
        for i = #list, 1, -1 do if list[i] and list[i].owner == owner then forget(list[i]) end end
      end
    end

    -- ---- drawing ----------------------------------------------------------------------------
    -- `zones` is what can be clicked, as last drawn, the topmost last.
    local zones, nzones = {}, 0
    local held = {}       -- by mouse button: what a press was on
    local BLOCK = { kind = "block" }
    local function zone(z) nzones = nzones + 1 zones[nzones] = z end
    local function zone_at(x, y)
      for i = nzones, 1, -1 do
        local z = zones[i]
        if x >= z.x and x < z.x + z.w and y >= z.y and y < z.y + z.h then return z end
      end
    end
    local function set(c, a) love.graphics.setColor(c[1] / 255, c[2] / 255, c[3] / 255, a or 1) end
    local BLACK, WHITE, GOOD = { 0, 0, 0 }, { 255, 255, 255 }, { 150, 220, 130 }
    local function words(s, x, y, c, f, align, w)
      s = tostring(s)
      if align == "right" then x = x - f:getWidth(s) elseif align == "center" then x = x + (w - f:getWidth(s)) / 2 end
      x = floor(x)
      set(BLACK)
      love.graphics.print(s, x + 1, y + 1)
      set(c)
      love.graphics.print(s, x, y)
    end
    local function fitted(img, x, y, w, h)
      local iw, ih = img:getDimensions()
      local k = min(w / iw, h / ih)
      love.graphics.draw(img, x + (w - iw * k) / 2, y + (h - ih * k) / 2, 0, k, k)
    end
    local function face(v, x, y, w, h)
      local base = G("faceBase")
      if not base then return end
      fitted(base, x, y, w, h)
      for k = 1, #FACE do if v.face[k] then fitted(v.face[k], x, y, w, h) end end
      if v.dead and G("kiaMask") then fitted(kiaMask, x, y, w, h) end
    end
    local function clock(s) return string.format("%d:%02d", floor(math.ceil(s) / 60), math.ceil(s) % 60) end
    -- Buttons and portraits, everything of a kind together: the fewer changes between boxes,
    -- pictures and words, the fewer draw calls.
    local cells, ncells = {}, 0
    local function draw_cells(on)
      local g, U = love.graphics, _G.QM.UI
      local C = U.colors
      local back, line, link, bad, text, dim = C.panel, C.line, C.link, C.bad, C.text, C.dim
      local font, small = U.font(15), U.font(12)
      g.setLineStyle("rough")
      g.setLineWidth(1)
      for i = 1, ncells do
        local v = cells[i]
        set(back, 0.85)
        g.rectangle("fill", v.x, v.y, v.w, v.h)
      end
      for i = 1, ncells do
        local v = cells[i]
        local wide = v.w > v.h * 1.6
        set(WHITE, (v.why or (v.wait or 0) > 0) and 0.4 or 1)
        v.drawn = v.image ~= nil or v.has_face == true
        if v.image then
          if wide then fitted(v.image, v.x + 2, v.y + 2, v.h - 4, v.h - 4) else fitted(v.image, v.x + 2, v.y + 2, v.w - 4, v.h - 4) end
        elseif v.has_face then face(v, v.x + 2, v.y + 2, v.w - 4, v.h - 4) end
      end
      local pulse = 0.55 + 0.45 * math.sin((love.timer and love.timer.getTime() or 0) * 6)
      for i = 1, ncells do
        local v = cells[i]
        if (v.wait or 0) > 0 and v.whole > 0 then
          set(BLACK, 0.55)
          local h = v.h * min(1, v.wait / v.whole)
          g.rectangle("fill", v.x, v.y + v.h - h, v.w, h)
        end
        if v.health then
          local part = max(0, min(1, v.health))
          set(BLACK)
          g.rectangle("fill", v.x, v.y - 5, v.w, 4)
          set(part > 0.5 and GOOD or part > 0.25 and link or bad)
          g.rectangle("fill", v.x, v.y - 5, v.w * part, 4)
        end
      end
      for i = 1, ncells do
        local v = cells[i]
        if v.warning then set(bad, pulse)
        elseif v.selected or aim and aim.button == v.of and v.kind == "button" then set(link)
        elseif on == v then set(text)
        else set(line, 0.9) end
        g.rectangle("line", v.x + 0.5, v.y + 0.5, v.w - 1, v.h - 1)
        if v.warning or v.selected then g.rectangle("line", v.x + 1.5, v.y + 1.5, v.w - 3, v.h - 3) end
      end
      g.setFont(font)
      for i = 1, ncells do
        local v = cells[i]
        local label = v.kind == "button" and v.of.label or v.label or not v.drawn and v.name
        if label then
          local f, x, w = font, v.x, v.w
          if v.drawn and v.w > v.h * 1.6 then x, w = v.x + v.h, v.w - v.h end
          local under = v.drawn and x == v.x
          if under or f:getWidth(tostring(label)) > w - 4 then f = small end
          g.setFont(f)
          words(label, x, under and v.y + v.h - 15 or v.y + floor((v.h - f:getHeight()) / 2), v.why and dim or text, f, "center", w)
          g.setFont(font)
          v.lift = under and 13 or 0
        else v.lift = 0 end
        if (v.wait or 0) > 0 then words(v.wait > 99 and clock(v.wait) or math.ceil(v.wait), v.x, v.y + floor(v.h / 2) - 9, text, font, "center", v.w) end
        if v.count ~= nil then words(v.count, v.x + v.w - 3, v.kind == "item" and v.y + v.h - 18 or v.y + 1, text, font, "right") end
      end
      g.setFont(small)
      for i = 1, ncells do
        local v = cells[i]
        if v.key then words(v.key, v.x + 3, v.y + 1, dim, small) end
        if v.price then words(v.price, v.x + 3, v.y + v.h - 15 - v.lift, v.short and bad or link, small) end
        if v.left then words("x" .. v.left, v.x + v.w - 3, v.y + v.h - 15 - v.lift, v.left == 0 and bad or text, small, "right") end
      end
    end

    local function tip_of(v)
      local b = v.kind == "button" and v.of or v.kind == "item" and v.item
      if not b or not (v.name or v.text) then return end
      -- Nothing the button doesn't say already.
      if v.kind == "button" and v.name == b.label and not (v.text or b.rows or v.cost or v.left or v.why) and v.wait <= 0 then return end
      local list = b.rows
      if type(list) == "function" then
        local ok, got = pcall(list)
        if not ok then
          b.rows = nil
          warn(tostring(v.of.id) .. ": rows failed, so they are left out: " .. tostring(got), v.of.owner)
        end
        list = ok and got
      end
      local out = {}
      for _, r in ipairs(type(list) == "table" and list or {}) do out[#out + 1] = r end
      for name, n in pairs(v.price and v.cost or {}) do out[#out + 1] = { "Price", tostring(n) .. " " .. label_of(name) } end
      if (v.wait or 0) > 0 then out[#out + 1] = { "Ready in", clock(v.wait) } end
      if v.left then out[#out + 1] = { "Left this battle", v.left } end
      local body = v.text or ""
      if v.why and v.why ~= "" and v.why ~= "None left this battle" then body = (body ~= "" and body .. " " or "") .. v.why .. "." end
      return { v.name or "", body, out, { v.x, v.y, v.w, v.h } }
    end

    local function draw_panel(o)
      local p, C, U = o.panel, _G.QM.Camera, _G.QM.UI
      local w, h = num(p.w) or 420, num(p.h) or 260
      local x, y = num(p.x) or (1280 - w) / 2, num(p.y) or (720 - h) / 2
      if p.at then
        local ax, ay = spot_of(p.at)
        if ax and ay then
          ax, ay = C.to_screen(ax, ay)
          x, y = ax - w / 2, ay - h - 30
          if y < 8 then y = ay + 30 end
        end
      end
      x, y = floor(max(8, min(1272 - w, x))), floor(max(8, min(712 - h, y)))
      local framed = p.frame ~= false
      local hits, tip, err = U._apart(function()
        local top = 0
        if framed then
          U.panel(x, y, w, h)
          if p.title or p.close ~= false then top = 34 end
          if p.title then U.text(p.title, x + 14, y + 8, w - 110, 20) end
        end
        p.draw(x + (framed and 14 or 0), y + (framed and top + 12 or 0), w - (framed and 28 or 0), h - (framed and top + 24 or 0), o.data)
        if framed and p.close ~= false then U.link("CLOSE", x + w - 22, y + 9, "right", { run = function() H.close(p.id) end }, 16) end
      end)
      if err then
        forget(p)
        warn("panel " .. p.id .. " failed, so it is taken out: " .. err, p.owner)
        return
      end
      if framed or p.pause then zone({ kind = "block", x = x, y = y, w = w, h = h, panel = p }) end
      for _, b in ipairs(hits) do
        if b.more.run or b.more.id then zone({ kind = "hit", x = b.x, y = b.y, w = b.w, h = b.h, panel = p, run = b.more.run or G(b.more.id .. "Button") }) end
      end
      return tip
    end

    local function dragged(hold)
      local sx, sy = _G.QM.Camera.mouse()
      return (sx - hold.sx) ^ 2 + (sy - hold.sy) ^ 2 > 64
    end
    -- The place in a row of portraits nearest to the pointer.
    local function slot(p)
      local sx, sy = _G.QM.Camera.mouse()
      local best, far
      for i = 1, p.n do
        local v = p.views[i]
        local d = (v.x + v.w / 2 - sx) ^ 2 + (v.y + v.h / 2 - sy) ^ 2
        if not far or d < far then best, far = i, d end
      end
      return best
    end

    local function draw_screen()
      local C = _G.QM.Camera
      local sx, sy, mx, my = C.mouse()
      local on = zone_at(sx, sy)
      nzones, ncells = 0, 0
      if not live() then return end
      if G("showFaces") ~= 0 then
        for _, r in pairs(shown_rows) do for i = 1, r.n do ncells = ncells + 1 cells[ncells] = r.views[i] end end
        for _, f in ipairs(folks) do if f.shown then for i = 1, f.n or 0 do ncells = ncells + 1 cells[ncells] = f.views[i] end end end
      end
      for i = 1, ncells do zone(cells[i]) end
      if ncells > 0 then draw_cells(on) end
      local h = held[1]
      if h and h.item and h.of.on_reorder and dragged(h) then
        local v, to = h.zone, h.of.views[slot(h.of)]
        set(_G.QM.UI.colors.link)
        if to then love.graphics.rectangle("fill", to.x, to.y + to.h + 2, to.w, 3) end
        set(WHITE, 0.8)
        if v.image then fitted(v.image, sx - v.w / 2, sy - v.h / 2, v.w, v.h) elseif v.has_face then face(v, sx - v.w / 2, sy - v.h / 2, v.w, v.h) end
        on = BLOCK
      end
      local tip = on and on.kind ~= "block" and tip_of(on)
      if not on and not aim and not frozen() then
        local c, e = clickable_at(mx, my)
        if c and c.text and not C._over_bar() then
          local ex, ey = spot_of(e)
          local x, y = C.to_screen(ex, ey)
          local f = _G.QM.UI.font(16)
          love.graphics.setFont(f)
          words(c.text, x - 200, y - (num(c.radius) or 20) * C.zoom() - 24, _G.QM.UI.colors.text, f, "center", 400)
        end
      end
      local open = {}
      for i, o in ipairs(opened) do open[i] = o end
      for _, o in ipairs(open) do tip = draw_panel(o) or tip end
      if tip then _G.QM.UI._draw_tip(tip) end
    end

    local function ring(x, y, r, c, a)
      set(BLACK, (a or 1) * 0.6)
      love.graphics.circle("line", x, y, r + 1.5)
      set(c, a)
      love.graphics.circle("line", x, y, r)
    end
    local function draw_map()
      if not live() then return end
      local C, U = _G.QM.Camera, _G.QM.UI
      local sx, sy, mx, my = C.mouse()
      love.graphics.setLineWidth(1.5)
      if aim then
        if G("mousePrompt") ~= aim.prompt then return finish(nil) end
        local sources = from(aim)
        -- The reach of the one nearest to the pointer: a circle for each would hide the map.
        local near, far
        for _, d in ipairs(sources) do
          local r = (d.x - mx) ^ 2 + (d.y - my) ^ 2
          if not far or r < far then near, far = d, r end
        end
        if near and num(aim.spec.reach) then ring(near.x, near.y, aim.spec.reach, U.colors.link, 0.7) end
        if not zone_at(sx, sy) then
          local t, why = pointed(aim, sources)
          ring(t.x, t.y, num(aim.spec.radius) or t.vehicle and 45 or 16, why and U.colors.bad or GOOD)
        end
      elseif not zone_at(sx, sy) and not frozen() then
        local c, e = clickable_at(mx, my)
        if c and not C._over_bar() then
          local x, y = spot_of(e)
          ring(x, y, num(c.radius) or e.callSign and 45 or 20, U.colors.link)
        end
      end
      for button, h in pairs(held) do
        if h.ground and (sx - h.sx) ^ 2 + (sy - h.sy) ^ 2 >= 625 then
          h.what.x, h.what.y = mx, my
          for i = #grounds, 1, -1 do
            local d = grounds[i]
            if d.dragging then
              local ok, mine = ask(d, "dragging", h.what)
              if ok and mine then selecting = false h.boxed = true break end
            end
          end
        end
      end
    end

    -- ---- the mouse and the keys -------------------------------------------------------------
    -- True: the game doesn't get it.
    local function pressed(button)
      held[button] = nil
      if not H.used or not live() then return false end
      local C = _G.QM.Camera
      local sx, sy, mx, my = C.mouse()
      local h = { sx = sx, sy = sy }
      local z = zone_at(sx, sy)
      if z then h.zone, h.of, h.item = z, z.of, z.item
      elseif frozen() then h.zone = BLOCK
      elseif aim then h.aim = true
      elseif (tonumber(G("mousePrompt")) or 0) > 0 or C._over_bar() then return false
      else
        local c, e = clickable_at(mx, my)
        if c and button == 1 then h.clickable, h.thing = c, e
        elseif #grounds > 0 then
          local p = game()
          h.ground = true
          h.what = { button = button, x0 = mx, y0 = my, x = mx, y = my,
            soldier = nearest(p.deployedTroops, mx, my, 14), vehicle = nearest(p.deployedVehicles, mx, my, 40) }
          held[button] = h
          return false
        else return false end
      end
      held[button] = h
      return true
    end
    local function clicked(z, h, button)
      if z.kind == "button" then
        if button == 1 then H.press(z.of.id) end
      elseif z.kind == "back" then
        if button == 1 then
          local stack = menus[z.row]
          if stack then stack[#stack] = nil if #stack == 0 then menus[z.row] = nil end end
          sound("perkUnclick")
          refresh()
        end
      elseif z.kind == "item" then
        if z.item ~= h.item then return end
        if button == 1 then pick(z.of, z.i)
        elseif button == 2 and z.of.on_right_click then ask(z.of, "on_right_click", z.item, z.i) end
      elseif z.kind == "hit" and button == 1 and z.run then
        local ok, err = pcall(z.run)
        if not ok then
          forget(z.panel)
          warn("panel " .. z.panel.id .. ": a button failed, so it is taken out: " .. tostring(err), z.panel.owner)
        end
      end
    end
    local function released(button)
      local h = held[button]
      held[button] = nil
      if not h then return false end
      if not live() then return not h.ground end
      local sx, sy, mx, my = _G.QM.Camera.mouse()
      if h.ground then
        local far = (sx - h.sx) ^ 2 + (sy - h.sy) ^ 2 >= 625
        local key = far and "on_drag" or "on_click"
        h.what.x, h.what.y = mx, my
        for i = #grounds, 1, -1 do
          local d = grounds[i]
          if d and d[key] then
            local ok, mine = ask(d, key, h.what)
            if ok and mine then selecting, mousePromptLock, dragingIcon = false, 0, 0 return true end
          end
        end
        if h.boxed then selecting = true end
        return false
      end
      if h.aim then
        if not aim then return true end
        if button ~= 1 then H.cancel() return true end
        local t, why = pointed(aim, from(aim))
        if why then refuse(why ~= "" and why or nil) else finish(t) end
      elseif h.clickable then
        local c, e = clickable_at(mx, my)
        -- A function's spots are made anew each time: the same place is the same thing.
        local x, y = spot_of(h.thing)
        local ex, ey = spot_of(e)
        if c == h.clickable and (e == h.thing or x == ex and y == ey) and c.on_click then ask(c, "on_click", e) end
      elseif h.zone ~= BLOCK then
        if h.item and button == 1 and h.of.on_reorder and dragged(h) then
          local to = slot(h.of)
          if to and to ~= h.zone.i and h.zone.item == h.item then ask(h.of, "on_reorder", h.item, h.zone.i, to) end
          return true
        end
        local z = zone_at(sx, sy)
        -- The same thing: a panel is drawn anew each frame.
        if z and (z == h.zone or z.kind == "hit" and z.panel == h.zone.panel and z.x == h.zone.x and z.y == h.zone.y) then clicked(z, h, button) end
      end
      return true
    end
    local function key_kept(key)
      if not H.used or not live() then return false end
      local o = opened[#opened]
      if o and o.panel.key then
        local ok, mine = ask(o.panel, "key", key)
        if ok and mine then return true end
      end
      if key == "escape" then
        for i = #opened, 1, -1 do
          local p = opened[i].panel
          if p.frame ~= false and p.close ~= false then H.close(p.id) return true end
        end
      elseif key == "backspace" then
        -- The game calls off its own prompt and closes its menus here.
        for row in pairs(menus) do menus[row] = nil end
        H.cancel()
      end
      return false
    end

    -- ---- in the game's place ----------------------------------------------------------------
    -- Before the game's look at what the mouse is on: the hidden pieces' buttons out, and all of
    -- them while the pointer is on something here, so nothing under it lights up.
    function _G.__qm_hud_buttons()
      if not H.used or not in_battle() then return end
      local ok, err = pcall(refresh)
      if not ok and not H.failed then H.failed = true warn("refresh: " .. tostring(err)) end
      local list = buttons
      if next(off) then
        local n = 0
        for i = 1, #list do
          local b = list[i]
          list[i] = nil
          local l = tostring(b.label)
          if not off[PIECE_OF[l] or PIECE_OF[l:match("^%a+_") or ""] or ""] then n = n + 1 list[n] = b end
        end
      end
      local sx, sy = _G.QM.Camera.mouse()
      if live() and (frozen() or zone_at(sx, sy)) then buttons = {} end
      -- The game clears its hover texts as it passes a button the pointer is not on.
      if #buttons == 0 then buttons[1] = Button.new(-99999, -99999, 1, 1, "qm_hud", "active", true, "") end
    end
    -- Number keys 1 to 7, which pick the faces' soldiers.
    function _G.__qm_hud_keys() return not off.faces end

    install = function()
      if H.installed or type(G("drawState0")) ~= "function" then return end
      H.installed = true
      local C = _G.QM.Camera
      C.install()
      C.on_map(draw_map, "qm:hud")
      -- One that fails leaves nothing to click where nothing is drawn.
      C.on_screen(function()
        local ok, err = pcall(draw_screen)
        if ok then return end
        nzones = 0
        if not H.failed then H.failed = true warn("drawing: " .. tostring(err)) end
      end, "qm:hud")
      for name, piece in pairs({ displaySpecMenu = "columns", displaySkillMenu = "columns", displayAbilityMenuz = "columns",
        displayMiniMap = "minimap", nonoSquare = "soldier_card", displayVehicle = "vehicle_card" }) do
        wrap(name, function(orig) return function(...) if not off[piece] then return orig(...) end end end)
      end
      wrap("floatyText", function(orig) return function(who, text, ...)
        if #filters > 0 and type(who) == "table" and type(text) == "string" then
          text = line_wanted(who, text)
          if not text then return end
        end
        return orig(who, text, ...)
      end end)
      wrap("runTime0", function(orig) return function(dt, ...)
        if frozen() then return end
        local p = game()
        for _, s in pairs(p and type(p.qmHud) == "table" and p.qmHud or {}) do
          if s.cooldown > 0 then s.cooldown = max(0, s.cooldown - (tonumber(dt) or 0)) end
        end
        return orig(dt, ...)
      end end)
      -- What the game counts beside the battle stands still with it.
      local services = package.loaded["includes/sessionServices"]
      if type(services) == "table" and type(services.update) == "function" then
        local update = services.update
        services.update = function(...)
          if not frozen() then return update(...) end
          local was = pause
          pause = 1
          update(...)
          if pause == 1 then pause = was end
        end
      end
      local function first(name, mine)
        local orig = love[name]
        love[name] = function(...)
          if mine(...) then return end
          if orig then return orig(...) end
        end
      end
      first("mousepressed", function(_, _, button) return pressed(button) end)
      first("mousereleased", function(_, _, button) return released(button) end)
      first("keypressed", key_kept)
      first("wheelmoved", function(_, dy)
        if not H.used or not live() then return false end
        local sx, sy = C.mouse()
        local z = zone_at(sx, sy)
        if not (z and z.panel and z.panel.wheel) then return false end
        ask(z.panel, "wheel", dy)
        return true
      end)
    end

    -- A battle's end takes what was open with it.
    local function clear()
      if aim then H.cancel() end
      menus, held, opened, nzones = {}, {}, {}, 0
      pieces_now()
    end
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        if not H.used then return end
        install()
        clear()
        if not E._resumed() then player.qmHud = nil end
        refresh()
      end, "qm:hud")
      E.on("battle_end", function() if H.used then clear() end end, "qm:hud")
      E.on("world_moved", function(by)
        local moved = {}
        for _, list in ipairs({ targets, panels }) do
          for _, d in ipairs(list) do
            local at = d.at
            if type(at) == "table" and num(at[1]) and not moved[at] then moved[at], at[1] = true, at[1] - by end
          end
        end
      end, "qm:hud")
    end

    -- main.lua has run: QM.Input is there, if anything uses it.
    function H._start()
      H.ready = true
      for _, b in ipairs(order) do bind(b) end
      for _, p in ipairs(folks) do bind_all(p) end
    end

    -- [hud] of a mod's qm.toml. Its where holds for all of it, beside a button's own.
    function H.load(mod_id, t)
      local whole = t.where
      if t.hide then H.hide(mod_id, t.hide, whole) end
      if t.lines then add_filter(mod_id, { hide = t.lines.hide, except = t.lines.except, where = whole }) end
      for name, r in pairs(t.rows or {}) do H.row(full(name, mod_id), r) end
      for _, b in ipairs(t.buttons or {}) do
        local d = {}
        for k, v in pairs(b) do if k ~= "id" then d[k] = v end end
        if _G.QM.Data and _G.QM.Data.icon then _G.QM.Data.icon(d) end
        local own = b.where
        if whole then d.where = own and function() return holds(whole) and holds(own) end or whole end
        H.button(full(b.id, mod_id), d)
      end
    end
  end
end
