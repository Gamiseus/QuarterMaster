-- QuarterMaster: images held for a while (QM.Images)
-- A game image (a global such as cloud1) shown as another while something holds: a battle
-- condition, a Campaign map. Each holder is an owner on a layer; the image shown is the one of
-- the highest layer (the latest held on that layer), and the game's own once nothing holds it.
-- An image is sized once, the first time it is held: its own size, scale or like, else the size
-- of the game's image it stands in for; then its place (QM.Sprites).
--   QM.Images.hold(owner, layer, name, image[, rule])   owner: any key ("conditions", ...)
--   QM.Images.release(owner)                             everything an owner holds goes
--   QM.Images.game(name)                                 the game's own image for a name
--   QM.Images.LAYERS = { maps = 10, conditions = 20 }
do
  _G.QM = _G.QM or {}
  if not _G.QM.Images then
    local I = { LAYERS = { maps = 10, conditions = 20 }, held = {}, games = {},
      sized = setmetatable({}, { __mode = "k" }), count = 0 }
    _G.QM.Images = I

    local function is_image(v)
      return type(v) == "userdata" or type(v) == "table"
    end
    I.is_image = is_image

    -- The game's image for a name: kept the first time anything holds it.
    function I.game(name)
      local g = I.games[name]
      if g == nil then return rawget(_G, name) end
      return g or nil
    end

    -- Shows the top holder's image for a name, or the game's.
    local function show(name)
      local top
      for _, h in ipairs(I.held[name] or {}) do
        if not top or h.layer > top.layer or (h.layer == top.layer and h.n > top.n) then top = h end
      end
      if top then
        rawset(_G, name, top.image)
      else
        rawset(_G, name, I.game(name))
        I.held[name] = nil
        I.games[name] = nil
      end
    end

    function I.size(img, rule, before)
      if I.sized[img] then return end
      I.sized[img] = true
      local S = _G.QM and _G.QM.Sprites
      if not S then return end
      rule = type(rule) == "table" and rule or {}
      if type(rule.size) == "table" then
        S.setSize(img, tonumber(rule.size[1]) or 0, tonumber(rule.size[2]) or 0)
      elseif tonumber(rule.scale) then
        S.setScale(img, tonumber(rule.scale))
      elseif type(rule.like) == "string" and is_image(I.game(rule.like)) then
        S.matchSize(img, I.game(rule.like))
      elseif is_image(before) then
        S.matchSize(img, before)
      end
      if rule.offset or rule.rotate or rule.flip or rule.draw_size then S.setTransform(img, rule) end
    end

    function I.hold(owner, layer, name, img, rule)
      if type(name) ~= "string" or not is_image(img) then return false end
      if I.games[name] == nil then I.games[name] = rawget(_G, name) or false end
      I.size(img, rule, I.game(name))
      local list = I.held[name] or {}
      I.held[name] = list
      for i = #list, 1, -1 do
        if list[i].owner == owner then table.remove(list, i) end
      end
      I.count = I.count + 1
      list[#list + 1] = { owner = owner, layer = tonumber(layer) or 0, image = img, n = I.count }
      show(name)
      return true
    end

    function I.release(owner)
      local names = {}
      for name, list in pairs(I.held) do
        for i = #list, 1, -1 do
          if list[i].owner == owner then
            table.remove(list, i)
            names[#names + 1] = name
          end
        end
      end
      for _, name in ipairs(names) do show(name) end
    end

    -- A sprites table as the loaders give it: name -> image, or { image = img, size, ... }.
    -- The game loads some images again as a battle is set up (the background, bg): the held
    -- image is shown again over the game's new one, which becomes the game's own.
    function I.refresh()
      for name, list in pairs(I.held) do
        local top
        for _, h in ipairs(list) do
          if not top or h.layer > top.layer or (h.layer == top.layer and h.n > top.n) then top = h end
        end
        local now = rawget(_G, name)
        if top and now ~= top.image then
          if now ~= nil then I.games[name] = now end
          show(name)
        end
      end
    end

    function I.hold_all(owner, layer, sprites)
      for name, s in pairs(type(sprites) == "table" and sprites or {}) do
        local img, rule = s, nil
        if type(s) == "table" and s.image ~= nil then img, rule = s.image, s end
        I.hold(owner, layer, name, img, rule)
      end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function() I.refresh() end, "qm:images")
    end
  end
end
