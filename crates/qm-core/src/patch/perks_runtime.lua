-- QuarterMaster: perks (QM.Perks)
-- A promoted soldier draws his next perk with assignNextPerk from the game's `perks` list (21,
-- numbered from 1), shows it with the images perk_<n> and the texts perkText<n>, and the game
-- checks one with hasPerk(soldier, n). QM.Perks adds perks to that draw (each with a number of
-- its own from 100000 up, the same for the same id every time, so saves keep them), changes
-- or takes out the game's, weights the draw and limits a perk to some classes, and gives a
-- perk's soldier a buff he holds.
--   QM.Perks.define(id, { name, text, icon = "<image>", buff = "<buff>", weight = 1,
--                         classes = { "rifle" }, on_gain = function(soldier) end })
--   QM.Perks.change("avenger" | 5, { name, text, icon, buff, weight, classes, remove = true })
--   QM.Perks.has(soldier, id), QM.Perks.give(soldier, id), QM.Perks.take(soldier, id)
--   QM.Perks.number(id), QM.Perks.GAME (the game's perks by number)
-- A perk gained is sent as the event perk_gained(soldier, id, number).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Perks then
    local P = { defs = {}, byNumber = {}, game = {}, order = {} }
    _G.QM.Perks = P

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Perks", tostring(msg)) else print("[QM][Perks] " .. tostring(msg)) end
    end

    P.GAME = {
      "slugger", "collector", "recon", "inglorious_basterd", "avenger", "mentor",
      "supply_enthusiast", "golden_boy", "mud_for_blood", "liaison_officer", "combat_pioneer",
      "psyko", "village_burner", "shell_shocked", "line_backer", "oathkeeper", "no_mercy",
      "raider", "unshaken", "eye_for_an_eye", "gunfighter",
    }
    P.GAME_NUMBER = {}
    for i, name in ipairs(P.GAME) do P.GAME_NUMBER[name] = i end
    -- New perks are numbered from here, well past the game's.
    P.FIRST = 100000

    -- The same number for the same id each time: a hash of it, the next free one if taken.
    local function number_for(id)
      local h = 5381
      for i = 1, #id do h = (h * 33 + id:byte(i)) % 900000 end
      local n = P.FIRST + h
      while P.byNumber[n] and P.byNumber[n].id ~= id do n = n + 1 end
      return n
    end

    -- A perk's number: a game perk's name or number, or a defined perk's id.
    function P.number(id)
      if type(id) == "number" then return id end
      if P.GAME_NUMBER[id] then return P.GAME_NUMBER[id] end
      local d = P.defs[id]
      return d and d.number or nil
    end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      rawset(_G, name, make(rawget(_G, name)))
    end

    local function events()
      local E = _G.QM and _G.QM.Events
      return E and E.emit and E or nil
    end

    local function copy_keys(src, d)
      if src.name ~= nil then d.name = src.name end
      if src.text ~= nil then d.text = src.text end
      if src.icon ~= nil then d.icon = src.icon end
      if src.icon_image ~= nil then d.icon_image = src.icon_image end
      if src.buff ~= nil then d.buff = src.buff end
      if src.weight ~= nil then d.weight = tonumber(src.weight) end
      if src.classes ~= nil then d.classes = type(src.classes) == "table" and src.classes or nil end
      if src.remove ~= nil then d.remove = src.remove == true end
      if type(src.on_gain) == "function" then d.on_gain = src.on_gain end
    end

    -- A new perk. Returns its number.
    function P.define(id, keys)
      if type(id) ~= "string" or id == "" then warn("define: a perk needs an id") return nil end
      keys = keys or {}
      if P.GAME_NUMBER[id] then return P.change(id, keys) end
      local d = P.defs[id]
      if not d then
        d = { id = id, number = number_for(id) }
        P.defs[id] = d
        P.byNumber[d.number] = d
        P.order[#P.order + 1] = id
      end
      copy_keys(keys, d)
      if not d.name then warn(id .. ": a perk needs a name") d.name = id end
      P.changed()
      return d.number
    end

    -- One of the game's perks changed (by name or number), or taken out of the draw.
    function P.change(which, keys)
      local n = P.number(which)
      if not n or n < 1 or n > #P.GAME then warn("change: " .. tostring(which) .. " is not one of the game's perks") return nil end
      local g = P.game[n] or { number = n, id = P.GAME[n] }
      P.game[n] = g
      copy_keys(keys or {}, g)
      P.changed()
      return n
    end

    -- A mod's icon file is shown at the size of the game's icon in its place (the first one's
    -- for a new number), as a replacement is: an icon drawn at twice the resolution shows at
    -- the game's size. The game's icons are kept as first seen, before any is replaced.
    local game_icon, placed = {}, setmetatable({}, { __mode = "k" })
    local function keep_game_icons(prefix, count)
      for n = 1, count do
        if game_icon[n] == nil then
          local g = rawget(_G, prefix .. n)
          if g ~= nil and not placed[g] then game_icon[n] = g end
        end
      end
    end
    local function sized(img, n, prefix)
      placed[img] = true
      local like = game_icon[n] or game_icon[1]
      if like and type(_G.__qm_sprite_inherit) == "function" then
        _G.__qm_sprite_inherit(like, img, prefix .. n, true)
      end
      return img
    end

    local function image_of(d)
      if d.icon_image then return d.icon_image end
      local img = d.icon and rawget(_G, d.icon)
      if type(img) == "userdata" or type(img) == "table" then return img end
      return nil
    end

    -- "Name: text", as the game writes its own.
    local function shown(name, text)
      if name and name ~= "" and text and text ~= "" then return name .. ": " .. text end
      return name or text or ""
    end

    -- Puts every perk where the game looks: perks[n], perkText<n>, perk_<n>. The game makes
    -- its list and images in love.load, after mods' code first runs, so this runs again later.
    function P.apply()
      local list = rawget(_G, "perks")
      if type(list) ~= "table" then return false end
      keep_game_icons("perk_", #P.GAME)
      for n, g in pairs(P.game) do
        local old = rawget(_G, "perkText" .. n)
        if g.oldText == nil and type(old) == "string" then g.oldText = old end
        local oname, otext
        if type(g.oldText) == "string" then oname, otext = g.oldText:match("^(.-):%s*(.*)$") end
        if g.name or g.text then
          _G["perkText" .. n] = shown(g.name or oname, g.text or otext or g.oldText)
        end
        if g.name then list[n] = g.name end
        if g.icon_image then sized(g.icon_image, n, "perk_") end
        local img = image_of(g)
        if img then _G["perk_" .. n] = img end
      end
      for _, id in ipairs(P.order) do
        local d = P.defs[id]
        list[d.number] = d.name
        _G["perkText" .. d.number] = shown(d.name, d.text)
        if d.icon_image then sized(d.icon_image, d.number, "perk_") end
        local img = image_of(d) or rawget(_G, "noSkill") or rawget(_G, "perk_1")
        if not image_of(d) and d.icon and not d.warned then
          warn(id .. ": there is no image " .. tostring(d.icon) .. "; it shows a blank one")
          d.warned = true
        end
        if img then _G["perk_" .. d.number] = img end
      end
      return true
    end

    local function fits(d, soldier)
      if not d or type(d.classes) ~= "table" or #d.classes == 0 then return true end
      for _, c in ipairs(d.classes) do
        if c == soldier.spec then return true end
      end
      return false
    end

    -- New perks since the last look are sent as perk_gained (and to the perk's on_gain).
    function P.noticed(soldier)
      if type(soldier) ~= "table" or type(soldier.perks) ~= "table" then return end
      local seen = tonumber(soldier.qmPerkCount)
      if not seen then
        -- First look: only the perk he was just given (the one he had drawn) is new.
        local last = soldier.perks[#soldier.perks]
        seen = (last ~= nil and last == soldier.nextPerk) and #soldier.perks - 1 or #soldier.perks
      end
      for i = seen + 1, #soldier.perks do
        local n = soldier.perks[i]
        local d = P.byNumber[n]
        local id = d and d.id or P.GAME[n] or n
        if d and d.on_gain then
          local ok, err = pcall(d.on_gain, soldier)
          if not ok then warn(tostring(id) .. ": on_gain failed: " .. tostring(err)) end
        end
        local E = events()
        if E then E.emit("perk_gained", soldier, id, n) end
      end
      soldier.qmPerkCount = #soldier.perks
    end

    -- The draw: the game's perks (weight 1, or as changed) and the new ones, by weight, never
    -- one he has, and only those his class may draw.
    function P.draw(soldier)
      P.apply()
      if type(soldier) ~= "table" then return end
      local owned = {}
      for _, n in ipairs(soldier.perks or {}) do owned[n] = true end
      local pool, total = {}, 0
      local function add(n, d)
        local w = 1
        if d and d.weight then w = d.weight end
        if d and d.remove then w = 0 end
        if w > 0 and not owned[n] and fits(d, soldier) then
          pool[#pool + 1] = { n, w }
          total = total + w
        end
      end
      for n = 1, #P.GAME do add(n, P.game[n]) end
      for _, id in ipairs(P.order) do add(P.defs[id].number, P.defs[id]) end
      if total <= 0 then soldier.nextPerk = nil return end
      local rnd = (_G.love and love.math and love.math.random) and love.math.random() or math.random()
      local r = rnd * total
      for _, e in ipairs(pool) do
        r = r - e[2]
        if r <= 0 then soldier.nextPerk = e[1] return end
      end
      soldier.nextPerk = pool[#pool][1]
    end

    -- assignNextPerk runs right after the game gives a soldier his perk: perk_gained is sent
    -- there, and the draw is ours once anything is set.
    function P.wrap()
      if P.wrapped or type(rawget(_G, "assignNextPerk")) ~= "function" then return end
      P.wrapped = true
      wrap("assignNextPerk", function(orig) return function(soldier, ...)
        P.noticed(soldier)
        if P.active then return P.draw(soldier) end
        return orig(soldier, ...)
      end end)
    end

    -- Held buffs: a perk's buff while he has the perk.
    local function holder(dude, out)
      for _, n in ipairs(dude.perks or {}) do
        local d = P.byNumber[n] or P.game[n]
        if d and d.buff then out[d.buff] = true end
      end
    end

    function P.changed()
      P.active = true
      P.apply()
      P.wrap()
      local any_buff = false
      for _, d in pairs(P.defs) do if d.buff then any_buff = true end end
      for _, g in pairs(P.game) do if g.buff then any_buff = true end end
      local B = _G.QM and _G.QM.Buffs
      if any_buff and B and B.hold_with and not P.holding then
        P.holding = true
        B.hold_with(holder)
      end
    end

    function P.has(soldier, id)
      local n = P.number(id)
      if not n or type(soldier) ~= "table" then return false end
      for _, x in ipairs(soldier.perks or {}) do
        if x == n then return true end
      end
      return false
    end

    function P.give(soldier, id)
      local n = P.number(id)
      if not n or type(soldier) ~= "table" or P.has(soldier, n) then return false end
      soldier.perks = soldier.perks or {}
      P.noticed(soldier)
      soldier.perks[#soldier.perks + 1] = n
      P.noticed(soldier)
      if soldier.nextPerk == n and type(rawget(_G, "assignNextPerk")) == "function" then assignNextPerk(soldier) end
      return true
    end

    function P.take(soldier, id)
      local n = P.number(id)
      if not n or type(soldier) ~= "table" or type(soldier.perks) ~= "table" then return false end
      for i = #soldier.perks, 1, -1 do
        if soldier.perks[i] == n then table.remove(soldier.perks, i) end
      end
      soldier.qmPerkCount = #soldier.perks
      return true
    end

    -- A save from when a mod's perk was loaded: the perk is taken off while that mod is not
    -- (its number would have no name or image), and the next one drawn again.
    function P.tidy()
      local troops = _G.player and _G.player.deployedTroops
      if type(troops) ~= "table" then return end
      for _, dude in ipairs(troops) do
        if type(dude) == "table" and type(dude.perks) == "table" then
          for i = #dude.perks, 1, -1 do
            local n = dude.perks[i]
            if type(n) == "number" and n >= P.FIRST and not P.byNumber[n] then table.remove(dude.perks, i) end
          end
          if dude.qmPerkCount == nil and P.wrapped then dude.qmPerkCount = #dude.perks end
          local nx = dude.nextPerk
          if type(nx) == "number" and nx >= P.FIRST and not P.byNumber[nx] then
            dude.nextPerk = nil
            if type(rawget(_G, "assignNextPerk")) == "function" then pcall(assignNextPerk, dude) end
          end
        end
      end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      local on = E.on
      E.on = function(name, fn, owner)
        local id = on(name, fn, owner)
        if name == "perk_gained" then P.heard = true P.wrap() end
        return id
      end
      E.on("battle_start", function()
        -- With no mod's perks and no perk_gained listener, the game's perks are left alone.
        if P.active then P.apply() end
        if P.active or P.heard then P.wrap() end
        P.tidy()
      end, "qm:perks")
      E.on("game_loaded", function() P.tidy() end, "qm:perks")
    end

    -- From a mod's [perks] in qm.toml: a game perk's name changes it; any other key is a new
    -- perk, <mod id>:<key>. A buff written in place is defined as <mod id>:perk_<key>.
    function P.load(mod_id, t)
      for key, keys in pairs(t or {}) do
        if type(keys) == "table" then
          local k = {}
          for a, b in pairs(keys) do k[a] = b end
          if _G.QM.Data and _G.QM.Data.icon then _G.QM.Data.icon(k) end
          if type(k.buff) == "table" then
            local B = _G.QM and _G.QM.Buffs
            local name = tostring(mod_id) .. ":perk_" .. tostring(key)
            if B and B.define then B.define(name, k.buff) end
            k.buff = name
          end
          if P.GAME_NUMBER[key] then P.change(key, k) else P.define(tostring(mod_id) .. ":" .. tostring(key), k) end
        end
      end
    end
  end
end
