-- QuarterMaster: placed objects (QM.Map)
-- The game keeps a map's objects in lists on player: placeables (crates, walls, cars: drawn with
-- a shadow at size / 10), deco (flat: trenches, pits, wrecks), buildings and rocks, each drawn
-- as the global its name holds (_G[name]). Their cover lies apart in player.groundType (boxes and
-- circles with a cover value), tied to the object by cheeseID, so destroying the object takes its
-- cover with it (deleteRelatedCover). QM.Map puts more of them on the map: through the game's
-- own builder where one takes a spot (createSandBagWall2, placeCivilianTruck ...), else as the
-- game's builders make them, cover and all. These tables are saved, so an object keeps a game
-- image's name; a new image is held on it as qmArt (drawn while its mod is loaded, the game's
-- image otherwise), and a new destroyed image as qmDestroyed.
--   QM.Map.place(object, x, y, { image, destroyed, size, rotation, cover, aura, side, id })
--     -> the object's entry. object: a name from QM.Map.OBJECTS ("car", "sandBags", "fence1" ...)
--     image, destroyed: an image or an image's global name. cover: a number (its value), false
--     (none) or { shape = "sides" | "box" | "round", value, width, length, radius, gap }.
--     aura = { buff, radius, targets = "allies" | "enemies" | "all" }: the buff held by every
--     soldier of the side (side, "allied" unless given) near it while it stands.
--   QM.Map.objects({ object, placed, id, near = { x, y, r }, list }) -> { { entry, list } ... }
--   QM.Map.remove(entry)   the object gone, with its cover and what its builder put down with it
--   QM.Map.footprint(entry, list) -> { x0, y0, x1, y1 }, the box it is drawn in
--   QM.Map.turn(entry, quarters)   turns a placed object and all its builder put down with it
--     (cover, clutter) quarters of a turn clockwise about the middle of its box; a quarter or
--     three only when the box is as wide as long. false when it can't.
--   QM.Map.occupied() -> { { box, kind, entry } }: buildings, roads, objects on the map now
--   QM.Map.fits(box, { roads, objects, pad, skip }) -> whether the box is clear of them
--   place = { { object | image, count, at, spread, line, gap, cover, aura, size, rotation,
--     destroyed, side, where } } on conditions, abilities and qm.toml [map]: at is a place
--   ("start", "front", "line", "enemy", "anywhere", "squad", "click" for an ability) or { x, y };
--   count objects scattered within spread of it (clear of buildings and other objects, by the
--   room their images take, where the map allows), or
--   with line = true one under another, gap apart (the object's length unless given).
--   An entry with an image and no object stands on "prop" (a crate without the mod).
--   QM.Map.set_variants(name, { { image | floor, roof, destroyed, weight, where } }, weight)
--     other images for every map object drawn with the game image name (a building's base
--     name for floor and roof, tree<n> for a tree): one is picked for each as it is first
--     drawn, against the game's own at weight (0), and kept on it.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Map then
    local M = { mods = {}, wrapped = false, cache = nil, clock = -1 }
    local unpack = rawget(_G, "unpack") or table.unpack
    _G.QM.Map = M

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Map", tostring(msg)) else print("[QM][Map] " .. tostring(msg)) end
    end

    local function random(n)
      n = math.max(1, math.floor(n))
      if _G.love and love.math and love.math.random then return love.math.random(n) end
      return math.random(n)
    end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      rawset(_G, name, make(rawget(_G, name)))
    end

    -- Cover as the game's builders lay it. sides: two boxes width wide either side of the
    -- object, gap from its middle, length long, facing across the map (whoever is behind one
    -- from the shooter is covered); box: one box around it, cover from every side; round: a
    -- circle. dx, dy move the box from the object's middle.
    local function sides(value, length, gap) return { shape = "sides", value = value, length = length, gap = gap, width = 30 } end
    local function box(value, width, length, dx, dy) return { shape = "box", value = value, width = width, length = length, dx = dx, dy = dy } end

    -- The game's map objects. list: where it is kept; image: its image (images: one of these
    -- at random); size, turn ("across": about 90 degrees either way, "random", or degrees);
    -- cover; radius (kept clear of others, and a losBlocker's sight radius); destroyed: the
    -- image the game leaves when it destroys one; build: the game's builder at a spot; roads:
    -- a street has them, and a map type stands some on its roads: "along" them (vehicles),
    -- "across" them (roadblocks) or true (as they fall).
    M.OBJECTS = {
      -- Built by the game's own builders.
      sandBags = { list = "placeables", image = "sandBags", build = "createSandBagWall2", roads = "across" },
      barrelWall = { list = "placeables", images = { "barrelWall1", "barrelWall2" }, build = "placeBarrelWall", roads = "across" },
      barricade = { list = "placeables", image = "barricade", build = "createBarricade", destroyed = "barricade_destroyed", roads = "across" },
      civilianTruck = { list = "placeables", image = "civilianTruck1", build = "placeCivilianTruck", destroyed = "civilianTruckDestroyed", roads = "along" },
      tanker = { list = "placeables", image = "tanker", build = "placeTanker", destroyed = "tankerDestroyed", roads = "along" },
      entanglement = { list = "placeables", image = "entanglement", build = "createEntanglement", args = "1xy", destroyed = "entanglementDestroyed", roads = "across" },
      cisternWagon = { list = "placeables", image = "cisternWagon", build = "createCisternWagon", destroyed = "boxCar_destroyed" },
      radar = { list = "placeables", image = "radarBase2", build = "createGermanEW" },
      defensivePosition = { list = "deco", image = "defensivePosition", build = "createDefensivePosition" },
      mortarPit = { list = "deco", image = "mortarPit", build = "createAchMortarPit" },
      shellScrape = { list = "deco", image = "shellScrape", build = "createShellScrape" },
      improvisedTrench = { list = "deco", image = "improvisedTrench", build = "createImprovisedTrench" },
      rubble = { list = "deco", image = "achRubbles", build = "createAchRubble", roads = true },
      reinforcedWagon = { list = "deco", image = "trainReinforcedWagon", build = "createReinforcedWagon" },
      flatBed = { list = "deco", image = "flatBed", build = "createFlatBed" },
      germanBuilding = { list = "buildings", image = "germanBuilding", build = "createGermanBuilding" },
      mediumGermanBuilding = { list = "buildings", image = "mediumGermanBuilding", build = "createMediumGermanBuilding" },
      cityBlock = { list = "buildings", image = "cityBlock", build = "createCityBlock" },
      boxCar = { list = "buildings", image = "boxCar", build = "createBoxCar" },
      bunker = { list = "buildings", image = "bunker2b", build = "createNewBunker2", args = "xyb" },
      -- Buildings whose builders choose their own spot: built aside, then moved, floors and all,
      -- so the middle of their floors stands at the spot.
      church = { list = "buildings", image = "church", build = "createChurch", move = true },
      bigHouse = { list = "buildings", image = "bigHouse", build = "createBigHouse", move = true },
      barn = { list = "buildings", image = "barn", build = "createBarn", move = true },
      farmHouse = { list = "buildings", image = "farmHouse", build = "createFarmHouse", move = true },
      smallHouse = { list = "buildings", image = "smallHouse", build = "createSmallHouse", move = true },
      tinyHouse = { list = "buildings", image = "tinyHouse", build = "createTinyHouse", move = true },
      manor = { list = "buildings", image = "manor", build = "createManor", move = true },
      workshop = { list = "buildings", image = "workshop", build = "createWorkshop", move = true },
      tent = { list = "buildings", image = "tent", build = "createTent", move = true },
      woodBunker = { list = "buildings", image = "bunker1", build = "createBunker", move = true },
      concreteBunker = { list = "buildings", image = "bunker2a", build = "createConcreteBunker", move = true },
      ruins = { list = "deco", images = { "ruins1", "ruins2" }, build = "createRuins1", builds = { "createRuins1", "createRuins2" }, move = true },
      ruinedTower = { list = "deco", image = "fortRuined", build = "createRuinedTower", move = true },
      rock = { list = "rocks", images = { "rock1", "rock2", "rock3", "rock4", "rock5" }, build = "createRock2" },
      -- The game's pieces that build themselves somewhere of their own choosing: built aside and
      -- moved here (river, bridge, crater), or given the spot (bigWater).
      river = { list = "deco", image = "river", build = "createRiver", args = "1", move = true, after = "riverClear", fixed = true },
      bridge = { list = "deco", image = "bridge", build = "createBridge", move = true, fixed = true },
      crater = { list = "deco", image = "crater", build = "createCraters", args = "1", move = true },
      bigWater = { list = "deco", image = "bigWater", build = "createBigWater", quarters = true },
      -- QuarterMaster's own, as the game's builders make them at the spot: a tomb with its cover
      -- (createTombs' tomb1 to 3), a cluster of mines round the spot.
      tomb = { list = "placeables", images = { "tomb1", "tomb2", "tomb3" }, maker = "tomb", destroyed = "tombDestroyed", fixed = true },
      minefield = { list = "mineField", maker = "minefield" },
      fire = { list = "fire", maker = "fire" },
      magdeburgHouse = { list = "buildings", image = "magdeburgHouse", maker = "magdeburgHouse" },
      -- Built as the game's builders build them.
      car = { list = "placeables", image = "car", size = 9.5, turn = "across", cover = sides(50, 110, 30), destroyed = "car_destroyed", roads = "along" },
      cart = { list = "placeables", image = "cart", size = 10, turn = "across", cover = sides(50, 50, 13), destroyed = "crate2_destroyed", roads = "along" },
      bigCart = { list = "placeables", image = "bigCart", size = 10, turn = -90, cover = sides(50, 70, 23), destroyed = "crate2_destroyed", roads = "along" },
      hayStack = { list = "placeables", image = "hayStack", size = 10, turn = "across", cover = sides(35, 80, 10), destroyed = "hayStack_destroyed" },
      hayBale = { list = "placeables", image = "hayBale", size = 10, turn = "random", destroyed = "hayBale_destroyed" },
      brickStack = { list = "placeables", image = "brickStack", size = 8, turn = 0, cover = sides(40, 90, 23), destroyed = "crate2_destroyed" },
      woodPile = { list = "placeables", image = "woodPile1", size = 10, turn = 90, cover = sides(50, 150, 20) },
      plankPile = { list = "placeables", image = "plankPile", size = 10, turn = 90, cover = sides(50, 150, 20) },
      obstacle = { list = "placeables", image = "obstacle", size = 10, turn = 0, radius = 75, cover = sides(40, 110, 30), roads = true },
      fence1 = { list = "placeables", image = "fence1", size = 10, turn = 0, radius = 50, cover = sides(50, 100, 10), destroyed = "fence1_destroyed" },
      fence2 = { list = "placeables", image = "fence2", size = 10, turn = 0, radius = 50, cover = sides(50, 100, 10), destroyed = "fence2_destroyed" },
      fence3 = { list = "placeables", image = "fence3", size = 10, turn = 0, radius = 50, cover = sides(50, 100, 10), destroyed = "fence3_destroyed" },
      achWall = { list = "placeables", image = "achWall", size = 10, turn = 0, radius = 50, cover = sides(50, 100, 10), destroyed = "achWallDestroyed" },
      barbWire = { list = "placeables", image = "barbWire", size = 10, turn = 90, wire = box(0, 31, 120, -20, -60), destroyed = "barbWireDestroyed", roads = "across" },
      dragonTooth = { list = "placeables", image = "dragonTooth", size = 10, turn = 90, radius = 25, cover = sides(30, 55, 25), destroyed = "dragonTooth_destroyed", roads = true },
      crate = { list = "placeables", images = { "crate1", "crate2", "crate3", "crate4", "crate5", "crate6" }, size = 10, turn = "random", destroyed = "crate1_destroyed", roads = true },
      barrel = { list = "placeables", images = { "barrel1", "barrel2" }, size = 10, turn = "random", destroyed = "crate2_destroyed", roads = true },
      wheelBarrow = { list = "placeables", image = "wheelBarrow", size = 10, turn = "random", destroyed = "crate2_destroyed", roads = true },
      ammoCrate = { list = "placeables", images = { "ammoCrateLargeClosed", "ammoCrateMedClosed", "ammoCrateSmallClosed" }, size = 10, turn = "random", destroyed = "crate1_destroyed", roads = true },
      bench = { list = "placeables", image = "bench", size = 10, turn = "random", destroyed = "bench_destroyed" },
      trench = { list = "deco", image = "trench", size = 10, turn = 0, radius = 90, cover = box(76, 40, 200, -20, -100) },
      -- A stand for a new image: a crate without the mod, a patch of dirt flat on the ground.
      prop = { list = "placeables", image = "crate1", size = 10, turn = 0, destroyed = "crate1_destroyed", roads = true },
      decal = { list = "deco", image = "dirt1", size = 10, turn = 0 },
    }
    -- The base of the wreck laid for an object with a destroyed image of its own where the game
    -- leaves only flying debris (and its name in saves).
    M.DEBRIS = "crate2_destroyed"
    -- What stands on the map changed: objects' buffs and auras are counted again.
    local function changed()
      local B = _G.QM.Buffs
      if B and B.objects_changed then B.objects_changed() end
    end
    M.LISTS = { "placeables", "deco", "buildings", "rocks", "groundType", "mineField", "fire" }
    -- Every list a builder's pieces are marked in (qmGroup).
    M.GROUP_LISTS = { "placeables", "deco", "buildings", "rocks", "groundType", "mineField", "fire", "forest", "leaves", "lootables" }

    -- QuarterMaster's builders, by a catalogue entry's maker: (x, y), as the game's take theirs.
    M.MAKERS = {}
    local function cheese_id() return love.math.random(1, 9999999999) end
    function M.MAKERS.tomb(x, y)
      local p = player
      p.placeables[#p.placeables + 1] = { name = "tomb" .. love.math.random(1, 3), x = x, y = y, size = 10, cheeseID = cheese_id() }
      local t = p.placeables[#p.placeables]
      for _, dx in ipairs({ -37, 10 }) do
        p.groundType[#p.groundType + 1] = { name = "dirt", incline = 0, x = x + dx, y = y - 25, radius = 0, width = 30, length = 55,
          offSet = 62, noisy = "yes", noiseRange = 300, slowy = "no", parts = "no", smoke = "no", water = "no", cover = 30,
          midpoint = x, cheeseID = t.cheeseID }
      end
    end
    -- createMineField's mines (as many, of its kinds by its odds), within 200 of the spot.
    function M.MAKERS.minefield(x, y)
      local p = player
      if type(p.mineField) ~= "table" then p.mineField = {} end
      if type(rawget(_G, "placeMine2")) ~= "function" then return end
      local n = love.math.random(1, 10)
      for _ = 1, n do
        local dice = love.math.random(1, 5)
        local kind = dice == 1 and "betty" or (dice == 2 and "APMine" or (dice == 3 and "ATMine2" or "ATMine"))
        local mx = x + love.math.random(-200, 200)
        local Mt = _G.QM.Maps
        local h = Mt and Mt.size and Mt.size().height or 720
        local my = math.max(20, math.min(h - 20, y + love.math.random(-150, 150)))
        placeMine2(mx, my, kind)
      end
    end

    -- A fire (QM.Fire): size as the game's createFire takes it, time in seconds (all battle long
    -- unless set; rain and water put it out), spreads as the game's do.
    function M.MAKERS.fire(x, y, opts)
      local F = _G.QM and _G.QM.Fire
      if type(player.fire) ~= "table" then player.fire = {} end
      if F then F.start(x, y, { size = opts and opts.size, time = opts and opts.time or "lasting", spreads = opts and opts.spreads }) end
    end

    -- One of createMagdeburdHouse's houses (the game lays up to six beside a road), its floor and
    -- props with it.
    function M.MAKERS.magdeburgHouse(x, y)
      local p = player
      local turned = type(rawget(_G, "setBuildingRotation")) == "function" and setBuildingRotation() or 0
      local h = { name = "magdeburgHouse", x = x, y = y, rotation = math.rad(turned), roofAlpha = 255, targetRoofAlpha = 255,
        fading = 0, fortifiable = "yes", fortified = 0, radius = 200, cheeseID = cheese_id(), save = 75 }
      p.buildings[#p.buildings + 1] = h
      p.groundType[#p.groundType + 1] = { name = "wood", incline = 0, x = x - 130, y = y - 90, radius = 0, width = 240, length = 160,
        offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no", parts = "no", smoke = "no", water = "no", cover = 55,
        roofed = true, midpoint = 0, cheeseID = h.cheeseID }
      if type(rawget(_G, "houseClear")) == "function" then houseClear(h) end
      for _ = 1, 5 do
        p.deco[#p.deco + 1] = { name = "houseProp" .. love.math.random(1, 23), x = x + 100 - love.math.random(1, 200),
          y = y + 100 - love.math.random(1, 200), size = 8, imunity = 1, rotation = math.rad(love.math.random(1, 360)) }
      end
    end

    -- The game's map object an entry is (its catalogue name), from its qmObject or its image.
    local by_image = {}
    for name, d in pairs(M.OBJECTS) do
      for _, img in ipairs(d.images or { d.image }) do
        if by_image[img] == nil and name ~= "prop" and name ~= "decal" then by_image[img] = name end
      end
    end
    function M.object_of(e)
      if type(e) ~= "table" then return nil end
      return e.qmObject or by_image[e.name]
    end

    local function is_image(v) return type(v) == "userdata" or type(v) == "table" end

    -- An image to draw an object with: an image (held under a global of its own, named once per
    -- key so a save finds it again) or a game image's global name.
    M.images = {}
    function M.image_name(img, key, like)
      if type(img) == "string" then
        if rawget(_G, img) == nil then warn("there is no image " .. img) return nil end
        return img
      end
      if not is_image(img) then return nil end
      local name = "qmmap:" .. tostring(key or img)
      if rawget(_G, name) ~= img then rawset(_G, name, img) end
      if like and not M.images[name] then
        M.images[name] = true
        local S = _G.QM and _G.QM.Sprites
        local base = rawget(_G, like)
        if S and S.matchSize and base ~= nil and base ~= img then S.matchSize(img, base) end
      end
      return name
    end

    -- Variants: a game image's name -> { weight = the game's own image's chance (0), list =
    -- { { art, destroyed, weight, where } } }. Each object drawn with that image gets one as
    -- it is first drawn, kept on it as qmArt (and qmDestroyed), or the game's (qmPick alone).
    M.variants = {}
    M.any_variants = false
    -- A variant's image name -> the game image it stands in for: drawn in that image's place
    -- (its [sprites] offset, rotate, flip and draw_size), so art drawn another way round turns
    -- as the game's image does. Images a place list puts down keep their own.
    M.turned = {}
    local placed = setmetatable({}, { __mode = "k" })
    local function in_place(a, img)
      local like = M.turned[a]
      if like == nil or placed[img] then return img end
      placed[img] = true
      local S = _G.QM and _G.QM.Sprites
      local base = rawget(_G, like)
      if S and S.transformOf and S.setTransform and base ~= nil and base ~= img and S.transformOf(img) == nil then
        local t = S.transformOf(base)
        if t ~= nil then S.setTransform(img, t) end
      end
      return img
    end

    local function fraction()
      if _G.love and love.math and love.math.random then return love.math.random() end
      return math.random()
    end

    -- Where a variant may come, as its where block says (nil: not here, true, "always", or a
    -- weight here). Outside a Campaign only its modes count.
    local function here(v)
      if v.where == nil then return true end
      local W = _G.QM and _G.QM.Where
      if not (W and W.check) then return true end
      return W.check(v.where, nil, true)
    end

    local function take(o, v)
      o.qmArt, o.qmDestroyed = v.art, v.destroyed
      if v.destroyed then M.wrap() end
    end

    -- The object's image, once: an "always" variant first, else by weight against the game's.
    local function choose(o, name)
      local set = M.variants[name]
      if not set then return end
      o.qmPick = true
      local pool, total = {}, set.weight
      for _, v in ipairs(set.list) do
        local h = here(v)
        if h == "always" then take(o, v) return end
        local w = v.weight
        if h == nil then w = 0 elseif type(h) == "number" then w = h end
        if w > 0 then
          pool[#pool + 1] = { v, w }
          total = total + w
        end
      end
      if total <= 0 then return end
      local r = fraction() * total - set.weight
      if r < 0 then return end
      for _, p in ipairs(pool) do
        r = r - p[2]
        if r < 0 then take(o, p[1]) return end
      end
    end
    M.choose = choose

    -- An image of one clear pixel: what the game's own pass draws for an object on a roof.
    local function blank()
      if M.blank == nil then
        local ok, img = pcall(function() return love.graphics.newImage(love.image.newImageData(1, 1)) end)
        M.blank = ok and img or false
      end
      return M.blank or nil
    end

    -- An image of nothing, by name (what a piece over the soldiers leaves when destroyed).
    function M.blank_name()
      local b = blank()
      return b and M.image_name(b, "blank") or nil
    end

    -- What draws an entry: its own image while it is loaded, else the game's.
    function M.img(o)
      if o.qmOnRoof ~= nil and not M.over_roofs then
        local b = blank()
        if b then return b end
      end
      local a = o.qmArt
      if a == nil and M.any_variants and o.qmPick == nil then
        choose(o, o.name)
        a = o.qmArt
      end
      if a ~= nil then
        local img = rawget(_G, a)
        if img ~= nil then return in_place(a, img) end
      end
      return _G[o.name]
    end
    _G.__qm_map_img = M.img

    -- A building's floor or roof (suffix "_floor", "_roof"): its variant's while loaded.
    function M.part(b, suffix)
      if b.qmArt == nil and M.any_variants and b.qmPick == nil then choose(b, b.name) end
      local a = b.qmArt
      if a ~= nil then
        local img = rawget(_G, a .. suffix)
        if img ~= nil then return img end
      end
      return _G[b.name .. suffix]
    end
    _G.__qm_map_part = M.part

    -- Objects on a roof (qmOnRoof: the building's cheeseID), drawn after the game's roofs, as
    -- clear as their roof (the game fades a roof when soldiers are inside).
    function M.roofs()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      local alpha
      for _, l in ipairs({ "placeables", "deco" }) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(e) == "table" and e.qmOnRoof ~= nil and tonumber(e.x) and tonumber(e.y) then
            if not alpha then
              alpha = {}
              for _, b in ipairs(type(p.buildings) == "table" and p.buildings or {}) do
                if type(b) == "table" and b.cheeseID ~= nil then alpha[b.cheeseID] = tonumber(b.roofAlpha) or 255 end
              end
            end
            local a = (alpha[e.qmOnRoof] or 255) / 255
            M.over_roofs = true
            local img = M.img(e)
            M.over_roofs = false
            if img and a > 0 then
              local k = (tonumber(e.size) or 10) / 10
              local ox, oy = img:getWidth() / 2, img:getHeight() / 2
              if l == "placeables" then
                love.graphics.setColor(0, 0, 0, 50 / 255 * a)
                love.graphics.draw(img, e.x + 5, e.y + 5, tonumber(e.rotation) or 0, k, k, ox, oy)
              end
              love.graphics.setColor(1, 1, 1, a)
              love.graphics.draw(img, e.x, e.y, tonumber(e.rotation) or 0, k, k, ox, oy)
            end
          end
        end
      end
      love.graphics.setColor(1, 1, 1, 1)
    end
    _G.__qm_map_roofs = M.roofs

    -- A tree (the game draws tree<type>): its variant's image while loaded.
    function M.tree(t)
      -- A piece over the soldiers casts no shadow: the game draws the shadow first, in black.
      if t.qmNoShadow then
        local get = love and love.graphics and love.graphics.getColor
        if get then
          local r, g, b, a = get()
          if r == 0 and g == 0 and b == 0 and (a or 1) < 0.3 then
            local none = blank()
            if none then return none end
          end
        end
      end
      local name = "tree" .. tostring(t.type)
      if t.qmArt == nil and M.any_variants and t.qmPick == nil then choose(t, name) end
      local a = t.qmArt
      if a ~= nil then
        local img = rawget(_G, a)
        if img ~= nil then return in_place(a, img) end
      end
      return _G[name]
    end
    _G.__qm_map_tree = M.tree

    local function cheese()
      local r = rawget(_G, "randNbr")
      return type(r) == "function" and r(9999999999) or random(999999999)
    end

    local function ground(p, t)
      local g = { name = t.name or "dirt", incline = 0, x = t.x, y = t.y, radius = t.radius or 0,
        width = t.width or 0, length = t.length or 0, offSet = 0, noisy = "yes", noiseRange = 300,
        slowy = t.slowy or "no", parts = "no", smoke = "no", water = "no", cover = t.cover or 0,
        midpoint = t.midpoint or 0, cheeseID = t.cheeseID, qmGroup = t.group }
      p.groundType[#p.groundType + 1] = g
      return g
    end

    -- A cover override from a place entry: nil keeps the object's, false takes it off, a
    -- number is its value, a table the whole cover.
    local function cover_for(def, c)
      if c == nil then return def.cover end
      if c == false or c == 0 then return nil end
      if tonumber(c) then
        local base = def.cover or box(0, 60, 60, -30, -30)
        local t = {}
        for k, v in pairs(base) do t[k] = v end
        t.value = tonumber(c)
        return t
      end
      if type(c) == "table" then
        local shape = c.shape or (c.radius and "round") or "sides"
        if shape == "sides" then
          local t = sides(tonumber(c.value) or 50, tonumber(c.length) or 100, tonumber(c.gap) or 10)
          t.width = tonumber(c.width) or t.width
          return t
        end
        if shape == "round" then return { shape = "round", value = tonumber(c.value) or 50, radius = tonumber(c.radius) or 50 } end
        local w, l = tonumber(c.width) or 60, tonumber(c.length) or 60
        return box(tonumber(c.value) or 50, w, l, -w / 2, -l / 2)
      end
      return def.cover
    end

    local function lay_cover(p, c, x, y, id, group)
      if not c then return end
      if c.shape == "sides" then
        local w, l, gap = c.width or 30, c.length, c.gap
        ground(p, { x = x - gap - w, y = y - l / 2, width = w, length = l, cover = c.value, midpoint = x, cheeseID = id, group = group })
        ground(p, { x = x + gap, y = y - l / 2, width = w, length = l, cover = c.value, midpoint = x, cheeseID = id, group = group })
      elseif c.shape == "round" then
        ground(p, { x = x, y = y, radius = c.radius, cover = c.value, cheeseID = id, group = group })
      else
        ground(p, { x = x + (c.dx or -c.width / 2), y = y + (c.dy or -c.length / 2), width = c.width,
          length = c.length, cover = c.value, cheeseID = id, group = group })
      end
    end

    local function turn(t)
      if type(t) == "number" then return math.rad(t) end
      if t == "random" then return math.rad(random(360)) end
      if t == "across" then
        local a = math.rad(90 + random(36) - 18)
        if random(2) == 1 then return a end
        return -a
      end
      return 0
    end

    local function pick(def)
      if def.images then return def.images[random(#def.images)] end
      return def.image
    end

    -- The lists as a builder finds them, and how many of their entries it left: some builders
    -- clear what is round them, so its own start after those, not after the count from before.
    local function entries(p)
      local was = {}
      for _, l in ipairs(M.LISTS) do
        local copy = {}
        for i, e in ipairs(type(p[l]) == "table" and p[l] or {}) do copy[i] = e end
        was[l] = copy
      end
      return was
    end
    local function kept_of(p, was)
      local n = {}
      for _, l in ipairs(M.LISTS) do
        local list, k = type(p[l]) == "table" and p[l] or {}, 0
        for _, e in ipairs(was[l]) do if list[k + 1] == e then k = k + 1 end end
        n[l] = k
      end
      return n
    end

    local function main_of(def, list, from)
      local names = {}
      for _, img in ipairs(def.images or { def.image }) do names[img] = true end
      for i = from + 1, #list do
        if names[list[i].name] then return list[i] end
      end
      return list[from + 1]
    end

    -- The box around the floors (ground with cover) laid from index g0 + 1 on, or nil.
    -- The box of the floors laid since g0: those of the building (cheeseID: the floors the game
    -- gives its id) when it has any, as a barn's hay bales lay floors of their own around it.
    local function floors_box(p, g0, id)
      local x0, y0, x1, y1
      local function add(a, b, c, d)
        x0, y0 = math.min(x0 or a, a), math.min(y0 or b, b)
        x1, y1 = math.max(x1 or c, c), math.max(y1 or d, d)
      end
      local own = false
      if id ~= nil then
        for i = g0 + 1, #p.groundType do
          local g = p.groundType[i]
          if type(g) == "table" and g.cheeseID == id and (tonumber(g.cover) or 0) > 0 then own = true break end
        end
      end
      for i = g0 + 1, #p.groundType do
        local g = p.groundType[i]
        if type(g) == "table" and (tonumber(g.cover) or 0) > 0 and type(g.x) == "number" and type(g.y) == "number"
          and (not own or g.cheeseID == id) then
          local r, w, l = tonumber(g.radius) or 0, tonumber(g.width) or 0, tonumber(g.length) or 0
          if r > 0 then add(g.x - r, g.y - r, g.x + r, g.y + r)
          elseif w > 0 and l > 0 then add(g.x, g.y, g.x + w, g.y + l) end
        end
      end
      if not x0 then return nil end
      return { x0, y0, x1, y1 }
    end
    M.floors_box = floors_box

    local function shift(o, dx, dy)
      if type(o.x) == "number" then o.x = o.x + dx end
      if type(o.y) == "number" then o.y = o.y + dy end
    end

    -- What lies on a building's floors and is not its own goes, with its cover; but not what a
    -- map type's group put down (its check refuses a building over those instead).
    local function clear_box(p, b, group, keep)
      for _, l in ipairs({ "deco", "placeables", "forest", "rocks" }) do
        local list = p[l]
        if type(list) == "table" then
          for i = #list, 1, -1 do
            local o = list[i]
            if type(o) == "table" and o.qmGroup ~= group and o.qmMapGroup == nil and type(o.x) == "number" and type(o.y) == "number"
                and o.x > b[1] and o.x < b[3] and o.y > b[2] and o.y < b[4] then
              local id = o.cheeseID
              if id ~= nil and id ~= 0 and id ~= keep and type(rawget(_G, "deleteRelatedCover")) == "function" then
                pcall(deleteRelatedCover, id)
              end
              table.remove(list, i)
            end
          end
        end
      end
    end

    -- Builds an object whose builder picks its own spot, aside (on empty lists, so it clears and
    -- checks nothing of the map), then moves all it made so its floors' middle stands at x, y.
    M.MOVE_LISTS = { "buildings", "deco", "placeables", "forest", "rocks", "leaves", "lootables" }
    local function build_moved(p, object, def, x, y, group)
      local name = def.builds and def.builds[random(#def.builds)] or def.build
      local fn = rawget(_G, name)
      if type(fn) ~= "function" then warn(object .. ": the game has no " .. tostring(name)) return nil end
      local kept = {}
      for _, l in ipairs(M.MOVE_LISTS) do kept[l] = p[l] p[l] = {} end
      local g0 = #p.groundType
      local v0 = type(p.deployedVehicles) == "table" and #p.deployedVehicles or 0
      local ok, err
      if def.args == "1" then ok, err = pcall(fn, 1) else ok, err = pcall(fn) end
      local fresh = {}
      for _, l in ipairs(M.MOVE_LISTS) do fresh[l] = type(p[l]) == "table" and p[l] or {} p[l] = kept[l] end
      local e = ok and main_of(def, fresh[def.list], 0) or nil
      if not e then
        for i = #p.groundType, g0 + 1, -1 do table.remove(p.groundType, i) end
        for i = type(p.deployedVehicles) == "table" and #p.deployedVehicles or 0, v0 + 1, -1 do table.remove(p.deployedVehicles, i) end
        warn(object .. ": " .. (ok and "the game's builder made nothing" or tostring(err)))
        return nil
      end
      local b = floors_box(p, g0, e.cheeseID)
      local cx, cy = e.x, e.y
      if b then cx, cy = (b[1] + b[3]) / 2, (b[2] + b[4]) / 2 end
      local dx, dy = x - cx, y - cy
      for _, l in ipairs(M.MOVE_LISTS) do
        if type(p[l]) ~= "table" then p[l] = {} end
        local dst = p[l]
        for _, o in ipairs(fresh[l]) do
          if type(o) == "table" then
            shift(o, dx, dy)
            o.qmGroup = group
            dst[#dst + 1] = o
          end
        end
      end
      for i = g0 + 1, #p.groundType do
        local g = p.groundType[i]
        if type(g) == "table" then
          shift(g, dx, dy)
          if type(g.midpoint) == "number" and g.midpoint ~= 0 then g.midpoint = g.midpoint + dx end
          g.qmGroup = group
        end
      end
      -- The gun some bunkers get stands in the bunker.
      for i = v0 + 1, type(p.deployedVehicles) == "table" and #p.deployedVehicles or 0 do
        shift(p.deployedVehicles[i], dx, dy)
        p.deployedVehicles[i].qmGroup = group
      end
      if b then
        b = { b[1] + dx, b[2] + dy, b[3] + dx, b[4] + dy }
        clear_box(p, b, group, e.cheeseID)
        e.qmBox = b
      end
      -- What the builder cleared round its own spot (nothing, aside), cleared here.
      local after = def.after and rawget(_G, def.after)
      if type(after) == "function" then pcall(after, e.x, e.cheeseID) end
      return e
    end

    -- One object at x, y.
    function M.place(object, x, y, opts)
      opts = opts or {}
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(p.groundType) ~= "table" then return nil end
      local def = M.OBJECTS[object]
      if not def then warn("there is no map object " .. tostring(object)) return nil end
      -- Pieces whose ground doesn't turn with them stay as built; a pond turns in quarters.
      if def.fixed then opts = setmetatable({ rotation = false }, { __index = opts })
      elseif def.quarters and tonumber(opts.rotation) then
        opts = setmetatable({ rotation = math.floor(tonumber(opts.rotation) / 90 + 0.5) * 90 }, { __index = opts })
      end
      x, y = tonumber(x) or 0, tonumber(y) or 0
      -- A group id as the game's cheeseIDs are: random, so ones in a save never meet new ones.
      local group = cheese()
      local e
      if def.move then
        e = build_moved(p, object, def, x, y, group)
        if not e then return nil end
        if tonumber(opts.rotation) and def.list ~= "buildings" then e.rotation = math.rad(tonumber(opts.rotation)) end
      elseif def.build or def.maker then
        local fn = def.maker and M.MAKERS[def.maker] or rawget(_G, def.build)
        if type(fn) ~= "function" then warn(object .. ": the game has no " .. tostring(def.build or def.maker)) return nil end
        local was = entries(p)
        local ok, err
        if def.args == "1xy" then ok, err = pcall(fn, 1, x, y)
        elseif def.args == "xyb" then ok, err = pcall(fn, x, y, "b")
        elseif def.args == "x" then ok, err = pcall(fn, x)
        else ok, err = pcall(fn, x, y, def.maker and opts or nil) end
        if not ok then warn(object .. ": " .. tostring(err)) return nil end
        local before = kept_of(p, was)
        for _, l in ipairs(M.LISTS) do
          local list = p[l]
          if type(list) == "table" then
            for i = before[l] + 1, #list do
              if type(list[i]) == "table" then list[i].qmGroup = group end
            end
          end
        end
        local list = p[def.list]
        if type(list) ~= "table" or #list <= before[def.list] then return nil end
        e = main_of(def, list, before[def.list])
        if opts.cover ~= nil then
          local c = cover_for(def, opts.cover)
          for i = before.groundType + 1, #p.groundType do
            local g = p.groundType[i]
            if (tonumber(g.cover) or 0) > 0 then g.cover = c and c.value or 0 end
          end
        end
        if tonumber(opts.rotation) then e.rotation = math.rad(tonumber(opts.rotation)) end
        if tonumber(opts.size) and e.size and def.list ~= "fire" then e.size = tonumber(opts.size) end
        if opts.center then
          local b = floors_box(p, before.groundType, e.cheeseID)
          if b then
            local dx, dy = x - (b[1] + b[3]) / 2, y - (b[2] + b[4]) / 2
            for _, l in ipairs(M.LISTS) do
              local list = p[l]
              if type(list) == "table" then
                for i = before[l] + 1, #list do
                  local o = list[i]
                  if type(o) == "table" then
                    shift(o, dx, dy)
                    if l == "groundType" and type(o.midpoint) == "number" and o.midpoint ~= 0 then o.midpoint = o.midpoint + dx end
                  end
                end
              end
            end
            e.qmBox = { b[1] + dx, b[2] + dy, b[3] + dx, b[4] + dy }
          end
        end
      else
        local list = p[def.list]
        if type(list) ~= "table" then return nil end
        local id = cheese()
        e = { name = pick(def), x = x, y = y, size = tonumber(opts.size) or def.size or 10,
          rotation = tonumber(opts.rotation) and math.rad(tonumber(opts.rotation)) or turn(def.turn),
          losBlocker = def.los and 1 or 0, radius = def.radius, cover = 0, save = 0, cheeseID = id,
          qmGroup = group }
        list[#list + 1] = e
        lay_cover(p, cover_for(def, opts.cover), x, y, id, group)
        if def.wire then
          local w = def.wire
          ground(p, { name = "wire", x = x + w.dx, y = y + w.dy, width = w.width, length = w.length,
            slowy = "yes", cheeseID = id, group = group })
        end
      end
      e.qmObject = object
      e.qmPlaced = opts.id or true
      if opts.side == "allied" or opts.side == "axis" then e.qmSide = opts.side end
      local base = e.name
      if opts.image ~= nil and def.list == "buildings" then
        warn(object .. ": a building is drawn as its floor and roof; its image stays the game's")
      elseif opts.image ~= nil then
        e.qmArt = M.image_name(opts.image, opts.image_key, base)
      end
      if opts.destroyed ~= nil then e.qmDestroyed = M.image_name(opts.destroyed, opts.destroyed_key, def.destroyed or base) end
      if type(opts.aura) == "table" and opts.aura.buff ~= nil and type(opts.aura.buff) ~= "string" then
        warn(object .. ": aura.buff is a buff's name (QM.Buffs.define makes one), not a " .. type(opts.aura.buff) .. "; the aura is left out")
      elseif type(opts.aura) == "table" and opts.aura.buff then
        e.qmAura = { buff = opts.aura.buff, radius = tonumber(opts.aura.radius) or 150,
          targets = opts.aura.targets or "allies", side = opts.side or "allied" }
        if _G.QM.Buffs and _G.QM.Buffs.placed_auras_used then _G.QM.Buffs.placed_auras_used() end
      end
      if e.qmArt or e.qmDestroyed then M.wrap() end
      changed()
      return e
    end

    -- Every object, or those a filter picks: object (a catalogue name), placed (true: put there
    -- by QuarterMaster, or the id it was placed with), near = { x, y, r }, list.
    function M.objects(f)
      f = f or {}
      local p = rawget(_G, "player")
      local out = {}
      if type(p) ~= "table" then return out end
      for _, l in ipairs(M.LISTS) do
        if l ~= "groundType" and (f.list == nil or f.list == l) and type(p[l]) == "table" then
          for _, e in ipairs(p[l]) do
            if type(e) == "table"
              and (f.object == nil or M.object_of(e) == f.object)
              and (f.placed == nil or (f.placed == true and e.qmPlaced ~= nil) or e.qmPlaced == f.placed)
              and (f.id == nil or e.qmPlaced == f.id) then
              local ok = true
              if type(f.near) == "table" then
                local dx = (tonumber(e.x) or 0) - (tonumber(f.near[1] or f.near.x) or 0)
                local dy = (tonumber(e.y) or 0) - (tonumber(f.near[2] or f.near.y) or 0)
                local r = tonumber(f.near[3] or f.near.r) or 100
                ok = dx * dx + dy * dy <= r * r
              end
              if ok then out[#out + 1] = { entry = e, list = l } end
            end
          end
        end
      end
      return out
    end

    -- An object gone, with its cover and everything its builder put down with it.
    function M.remove(e)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(e) ~= "table" then return false end
      local group, gone = e.qmGroup, false
      for _, l in ipairs(M.GROUP_LISTS) do
        local list = p[l]
        if type(list) == "table" then
          for i = #list, 1, -1 do
            local x = list[i]
            if x == e or (group ~= nil and type(x) == "table" and x.qmGroup == group) then
              table.remove(list, i)
              gone = true
            end
          end
        end
      end
      if e.cheeseID ~= nil and type(rawget(_G, "deleteRelatedCover")) == "function" then deleteRelatedCover(e.cheeseID) end
      changed()
      return gone
    end

    -- An object with everything its builder put down with it (a placement taken back), a
    -- bunker's gun too.
    local function undo(e)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      local group = e.qmGroup
      local function take(list)
        for i = type(list) == "table" and #list or 0, 1, -1 do
          local x = list[i]
          if x == e or (group ~= nil and type(x) == "table" and x.qmGroup == group) then table.remove(list, i) end
        end
      end
      for _, l in ipairs(M.GROUP_LISTS) do take(p[l]) end
      take(p.deployedVehicles)
      changed()
    end
    M.undo = undo

    -- The box an entry is drawn in, { x0, y0, x1, y1 }: a building's floors (or the box it was
    -- placed with), else its image at its size and turn. nil when it has no image to measure.
    local function floors_of(p, e)
      local x0, y0, x1, y1
      for _, g in ipairs(p.groundType or {}) do
        if type(g) == "table" and g.cheeseID == e.cheeseID and (tonumber(g.cover) or 0) > 0
            and (tonumber(g.width) or 0) > 0 and (tonumber(g.length) or 0) > 0 and type(g.x) == "number" then
          x0, y0 = math.min(x0 or g.x, g.x), math.min(y0 or g.y, g.y)
          x1, y1 = math.max(x1 or g.x + g.width, g.x + g.width), math.max(y1 or g.y + g.length, g.y + g.length)
        end
      end
      if x0 then return { x0, y0, x1, y1 } end
      return nil
    end
    function M.footprint(e, list)
      if type(e) ~= "table" or type(e.x) ~= "number" or type(e.y) ~= "number" then return nil end
      if e.qmBox then return e.qmBox end
      local p = rawget(_G, "player")
      if list == "buildings" and e.name ~= "camNet" and type(p) == "table" then
        local b = floors_of(p, e)
        if b then return b end
        local r = (tonumber(e.radius) or 100) * 0.6
        return { e.x - r, e.y - r, e.x + r, e.y + r }
      end
      local img = list == "buildings" and rawget(_G, e.name .. "_roof") or M.img(e)
      if not (img and img.getWidth) then return nil end
      local k = list == "buildings" and 1 or (tonumber(e.size) or 10) / 10
      local w, h = img:getWidth() * k, img:getHeight() * k
      local a = tonumber(e.rotation) or 0
      local c, s = math.abs(math.cos(a)), math.abs(math.sin(a))
      local hw, hh = (w * c + h * s) / 2, (w * s + h * c) / 2
      return { e.x - hw, e.y - hh, e.x + hw, e.y + hh }
    end

    M.TURN_LISTS = { "buildings", "deco", "placeables", "forest", "rocks", "leaves", "lootables", "groundType" }
    function M.turn(e, quarters)
      quarters = math.floor(tonumber(quarters) or 0) % 4
      if type(e) ~= "table" then return false end
      if quarters == 0 then return true end
      local p = rawget(_G, "player")
      local list = "placeables"
      if type(p) == "table" then
        for _, l in ipairs({ "buildings", "deco", "placeables", "rocks" }) do
          for _, o in ipairs(type(p[l]) == "table" and p[l] or {}) do
            if o == e then list = l end
          end
        end
      end
      local b = M.footprint(e, list)
      if type(p) ~= "table" or not b then return false end
      if quarters % 2 == 1 and math.abs((b[3] - b[1]) - (b[4] - b[2])) > 10 then return false end
      local cx, cy = (b[1] + b[3]) / 2, (b[2] + b[4]) / 2
      local c, s = ({ 0, -1, 0 })[quarters], ({ 1, 0, -1 })[quarters]
      local function pt(x, y)
        local dx, dy = x - cx, y - cy
        return cx + dx * c - dy * s, cy + dx * s + dy * c
      end
      local function box(x0, y0, x1, y1)
        local ax, ay = pt(x0, y0)
        local bx, by = pt(x1, y1)
        return math.min(ax, bx), math.min(ay, by), math.max(ax, bx), math.max(ay, by)
      end
      local group = e.qmGroup
      for _, l in ipairs(M.TURN_LISTS) do
        for _, o in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(o) == "table" and (o == e or (group ~= nil and o.qmGroup == group))
              and type(o.x) == "number" and type(o.y) == "number" then
            if l == "groundType" then
              if (tonumber(o.radius) or 0) ~= 0 or not (tonumber(o.width) and tonumber(o.length)) then
                o.x, o.y = pt(o.x, o.y)
              else
                local x0, y0, x1, y1 = box(o.x, o.y, o.x + o.width, o.y + o.length)
                o.x, o.y, o.width, o.length = x0, y0, x1 - x0, y1 - y0
                if quarters == 2 and type(o.midpoint) == "number" and o.midpoint ~= 0 and o.midpoint ~= 1 then
                  o.midpoint = 2 * cx - o.midpoint
                end
              end
            else
              o.x, o.y = pt(o.x, o.y)
              if o == e or type(o.rotation) == "number" then o.rotation = (tonumber(o.rotation) or 0) + quarters * math.pi / 2 end
            end
          end
        end
      end
      for _, v in ipairs(group ~= nil and type(p.deployedVehicles) == "table" and p.deployedVehicles or {}) do
        if v.qmGroup == group then v.x, v.y = pt(v.x, v.y) end
      end
      if e.qmBox then
        local x0, y0, x1, y1 = box(e.qmBox[1], e.qmBox[2], e.qmBox[3], e.qmBox[4])
        e.qmBox[1], e.qmBox[2], e.qmBox[3], e.qmBox[4] = x0, y0, x1, y1
      end
      changed()
      local St = _G.QM.Structures
      if St and St.touch then St.touch() end
      return true
    end

    -- What already takes room on the map: { { box, kind } } with kind "building", "road" or
    -- "object" (a map object of the catalogue, a camouflage net). Pebbles, dirt and clutter
    -- don't count.
    function M.occupied()
      local p = rawget(_G, "player")
      local out = {}
      if type(p) ~= "table" then return out end
      for _, e in ipairs(type(p.buildings) == "table" and p.buildings or {}) do
        local b = M.footprint(e, "buildings")
        if b then out[#out + 1] = { b, e.name == "camNet" and "object" or "building", e } end
      end
      for _, r in ipairs(type(p.road) == "table" and p.road or {}) do
        local img = type(r) == "table" and rawget(_G, r.name)
        if img and img.getWidth and type(r.x) == "number" then
          local k = (tonumber(r.size) or 10) / 10
          local w, h = img:getWidth() * k, img:getHeight() * k
          local turned = math.abs(math.sin(tonumber(r.rotation) or 0)) > 0.5
          if turned then w, h = h, w end
          out[#out + 1] = { { r.x - w / 2, r.y - h / 2, r.x + w / 2, r.y + h / 2 }, "road", r }
        end
      end
      for _, l in ipairs({ "placeables", "deco", "rocks" }) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          local o = M.object_of(e)
          if o and o ~= "decal" then
            local b = M.footprint(e, l)
            -- Ruins stand as buildings do.
            if b then out[#out + 1] = { b, (o == "ruins" or o == "ruinedTower") and "building" or "object", e } end
          end
        end
      end
      return out
    end

    -- Whether a box is clear of what is in occupied: roads (unless opts.roads), buildings and
    -- objects, pad apart (10).
    function M.fits_in(occ, b, opts)
      opts = opts or {}
      local pad = tonumber(opts.pad) or 10
      for _, o in ipairs(occ) do
        local c, kind = o[1], o[2]
        if o[3] ~= opts.skip and (kind ~= "road" or not opts.roads) and (kind ~= "object" or opts.objects ~= false) then
          local q = kind == "road" and 0 or pad
          if b[1] < c[3] + q and b[3] > c[1] - q and b[2] < c[4] + q and b[4] > c[2] - q then return false end
        end
      end
      return true
    end
    function M.fits(b, opts) return M.fits_in(M.occupied(), b, opts) end

    -- Where a place entry's objects go.
    local function spot(at, ctx)
      if type(at) == "table" then return tonumber(at[1] or at.x) or 0, tonumber(at[2] or at.y) or 0 end
      if at == "click" then
        if ctx.x then return ctx.x, ctx.y end
        at = "front"
      end
      local C = _G.QM and _G.QM.Conditions
      if C and C.place then return C.place(at or "front", ctx.by) end
      return 600, 450
    end

    local function clear_at(x, y, radius)
      local sane = rawget(_G, "mapSanity")
      if type(sane) ~= "function" then return true end
      local ok, r = pcall(sane, { x = x, y = y, radius = radius or 25 })
      return not ok or r ~= false
    end
    M.clear_at = clear_at

    local function length_of(def)
      local c = def.cover or def.wire
      if c and c.length then return c.length end
      return (def.radius or 50) * 2
    end

    -- A place entry's objects: how many were put down.
    function M.place_entry(pl, ctx)
      ctx = ctx or {}
      if type(pl) ~= "table" then return 0 end
      if pl.where ~= nil then
        -- Steps and sectors are the Campaign's (Classic keeps a step count of its own,
        -- player.gainz): outside it only a block of modes alone can hold.
        local W = _G.QM and _G.QM.Where
        if not (W and W.check and W.check(pl.where)) then return 0 end
      end
      local object = pl.object or "prop"
      local def = M.OBJECTS[object]
      if not def then warn("there is no map object " .. tostring(object)) return 0 end
      local count = math.max(1, math.floor(tonumber(pl.count) or 1))
      local bx, by = spot(pl.at or ctx.at, ctx)
      local spread = tonumber(pl.spread) or (count > 1 and 150 or 0)
      local gap = tonumber(pl.gap) or length_of(def)
      -- A named place's height is a roll: moved so the whole of a line stands on the map, or
      -- from its top edge as much as there is room for.
      local at = pl.at or ctx.at
      if pl.line and type(at) ~= "table" and at ~= "click" then
        local Mt = _G.QM and _G.QM.Maps
        local H = Mt and Mt.size and Mt.size().height or 720
        local reach = ((count - 1) * gap + length_of(def)) / 2
        by = math.max(reach, math.min(H - reach, by))
      end
      local opts = { image = pl.qmImage or pl.image, image_key = pl.qmImageKey, destroyed = pl.qmDestroyedImage or pl.destroyed,
        destroyed_key = pl.qmDestroyedKey, size = pl.size, rotation = pl.rotation, cover = pl.cover,
        aura = pl.aura, side = pl.side or ctx.side, id = ctx.id, time = pl.time, spreads = pl.spreads }
      -- A file name that was never loaded is not a game image's name.
      if type(opts.image) == "string" and opts.image:match("%.%a+$") then opts.image = nil end
      if type(opts.destroyed) == "string" and opts.destroyed:match("%.%a+$") then opts.destroyed = nil end
      local n = 0
      -- ctx.spot() -> x, y[, degrees] picks each spot instead; ctx.check(entry) takes a placed
      -- one back when false, and up to ctx.tries spots are tried (1).
      local base_rot = opts.rotation
      local check, tries = ctx.check, ctx.tries
      -- Scattered ones keep off buildings and other objects (a line or a single spot is put
      -- where it is asked for).
      if not check and not ctx.spot and spread > 0 and not pl.line then
        check = function(e, l)
          local b = M.footprint(e, l)
          return not b or M.fits_in(M.occupied(), b, { roads = true, skip = e })
        end
        tries = tries or 12
      end
      for i = 1, count do
        for try = 1, math.max(1, math.floor(tonumber(tries) or 1)) do
          local x, y
          opts.rotation = base_rot
          if ctx.spot then
            local deg
            x, y, deg = ctx.spot()
            if base_rot == nil and deg then opts.rotation = deg end
          elseif pl.line then
            x, y = bx, by + (i - (count + 1) / 2) * gap
          else
            for _ = 1, 20 do
              if spread > 0 then
                local a, d = math.rad(random(360)), random(math.floor(spread))
                x, y = bx + math.cos(a) * d, by + math.sin(a) * d
              else
                x, y = bx, by
              end
              if spread <= 0 or clear_at(x, y, def.radius) then break end
            end
          end
          local e = x and M.place(object, x, y, opts)
          -- The last try of a scatter stands wherever it fell, as before; a map type's own
          -- check (ctx.check) drops it instead.
          if e and check and not check(e, def.list) and (ctx.check or try < tries) then
            undo(e)
            e = nil
          end
          if e then
            n = n + 1
            break
          end
        end
      end
      opts.rotation = base_rot
      return n
    end

    -- A list of place entries (a condition's, an ability's, a mod's [map]).
    function M.place_list(list, ctx)
      local n = 0
      for _, pl in ipairs(type(list) == "table" and list or {}) do n = n + M.place_entry(pl, ctx) end
      return n
    end

    -- A list's images, loaded once so a save finds them under the same names: image_file (a
    -- qm.toml path) or image (an image or a game image's name); destroyed the same.
    function M.prepare(list, owner)
      if type(list) ~= "table" then return list end
      local D = _G.QM and _G.QM.Data
      for i, pl in ipairs(list) do
        if type(pl) == "table" then
          if pl.object == nil and (pl.image ~= nil or pl.image_file ~= nil) then pl.object = "prop" end
          if type(pl.aura) == "table" and type(pl.aura.buff) == "table" then
            local B = _G.QM and _G.QM.Buffs
            local name = tostring(owner) .. ":place" .. i .. "_aura"
            if B and B.define then B.define(name, pl.aura.buff) end
            pl.aura.buff = name
          end
          for _, k in ipairs({ "image", "destroyed" }) do
            local file = pl[k .. "_file"]
            local key = pl[k .. "_key"]
            local img = pl[k]
            if type(file) == "string" then
              img = D and D.image and D.image(file) or nil
              key = key or (tostring(owner) .. ":" .. file)
              if not img then warn(tostring(owner) .. ": place[" .. i .. "]." .. k .. ": " .. file .. " is missing; the game's image stays") end
            elseif is_image(img) then
              key = key or (tostring(owner) .. ":" .. k .. i)
            end
            if k == "image" then pl.qmImage, pl.qmImageKey = img, key else pl.qmDestroyedImage, pl.qmDestroyedKey = img, key end
            if is_image(img) then
              local def = M.OBJECTS[pl.object or "prop"] or {}
              local like = k == "image" and (def.image or (def.images and def.images[1])) or (def.destroyed or M.DEBRIS)
              M.image_name(img, key, like)
            end
          end
        end
      end
      return list
    end

    -- The game's destruction (it destroys every standing object, tree and building in a blast):
    -- one with a destroyed image of its own leaves it, on the deco the game leaves where it
    -- stood, or on one laid for it where the game leaves only flying debris (sandbags, piles,
    -- barrel walls). A bunker that the game rebuilds as its next stage leaves nothing. The wreck
    -- of one drawn with an image of its own keeps that image's name (qmWas), for QM.Structures.
    function M.wrap()
      if M.wrapped or type(rawget(_G, "destruction")) ~= "function" then return end
      M.wrapped = true
      wrap("destruction", function(orig) return function(x, y, radius, ...)
        local p = rawget(_G, "player")
        local ours, nd = {}, 0
        if type(p) == "table" and type(p.deco) == "table" then
          nd = #p.deco
          for _, l in ipairs({ "placeables", "forest", "buildings" }) do
            for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
              if type(e) == "table" and (e.qmDestroyed or e.qmArt) then ours[#ours + 1] = { e, l } end
            end
          end
        end
        local r = { orig(x, y, radius, ...) }
        if #ours == 0 then return unpack(r) end
        local still = {}
        for _, l in ipairs({ "placeables", "forest", "buildings" }) do
          for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do still[e] = true end
        end
        for _, o in ipairs(ours) do
          local e, list = o[1], o[2]
          if not still[e] then
            local left = false
            for i = nd + 1, #p.deco do
              local d = p.deco[i]
              if type(d) == "table" and d.x == e.x and d.y == e.y and d.qmArt == nil and d.qmWas == nil then
                d.qmArt, d.qmWas, left = e.qmDestroyed, e.qmArt, true
                break
              end
            end
            if not left and e.qmDestroyed and list ~= "buildings" then
              local def = M.OBJECTS[M.object_of(e) or ""] or {}
              p.deco[#p.deco + 1] = { name = def.destroyed or M.DEBRIS, x = e.x, y = e.y, size = e.size or 10,
                rotation = e.rotation or 0, qmArt = e.qmDestroyed, qmWas = e.qmArt }
            end
          end
        end
        return unpack(r)
      end end)
    end

    -- The image a variant's wreck is sized like: the game's wreck of the object, or of a tree.
    local function wreck_of(name)
      if name:match("^tree%d+$") then return "tree_destroyed" end
      local def = M.OBJECTS[by_image[name] or ""]
      return def and def.destroyed or M.DEBRIS
    end

    -- Variants for a game image (name): list = { { image | floor, roof, destroyed, weight,
    -- where } }, each image an image, a game image's name, or a file (image_file, its full path)
    -- with image_key, its name in saves; weight: the game's own image's chance (0). A later
    -- call for the same name adds to the list.
    function M.set_variants(name, list, weight, owner)
      if type(name) ~= "string" or type(list) ~= "table" then return 0 end
      local D = _G.QM and _G.QM.Data
      local set = M.variants[name] or { weight = 0, list = {} }
      if tonumber(weight) then set.weight = math.max(0, tonumber(weight)) end
      local building = rawget(_G, name) == nil and rawget(_G, name .. "_floor") ~= nil
      local n = 0
      for i, v in ipairs(list) do
        if type(v) == "table" then
          local imgs, keys, missing = {}, {}, false
          for _, k in ipairs({ "image", "floor", "roof", "destroyed" }) do
            local img, key = v[k], v[k .. "_key"]
            if type(v[k .. "_file"]) == "string" then
              img = D and D.image and D.image(v[k .. "_file"]) or nil
              key = key or (tostring(owner) .. ":" .. v[k .. "_file"])
              if not img then missing = true end
            elseif is_image(img) then
              key = key or (tostring(owner) .. ":" .. name .. ":" .. k .. i)
            end
            imgs[k], keys[k] = img, key
          end
          local e = { weight = math.max(0, tonumber(v.weight) or 1), where = v.where }
          if missing then
            warn(tostring(owner) .. ": " .. name .. " variants[" .. i .. "]: a file is missing; the variant is left out")
          elseif building then
            local base = keys.floor or keys.roof or (tostring(owner) .. ":" .. name .. ":" .. i)
            if imgs.floor ~= nil then M.image_name(imgs.floor, base .. "_floor", name .. "_floor") end
            if imgs.roof ~= nil then M.image_name(imgs.roof, base .. "_roof", name .. "_roof") end
            if imgs.floor ~= nil or imgs.roof ~= nil then e.art = "qmmap:" .. base end
            if imgs.destroyed ~= nil then e.destroyed = M.image_name(imgs.destroyed, keys.destroyed, name .. "_destroyed") end
          else
            if imgs.image ~= nil then
              e.art = M.image_name(imgs.image, keys.image, name)
              if e.art then M.turned[e.art] = name end
            end
            if imgs.destroyed ~= nil then
              e.destroyed = M.image_name(imgs.destroyed, keys.destroyed, wreck_of(name))
              if e.destroyed then M.turned[e.destroyed] = wreck_of(name) end
            end
          end
          if e.art then
            set.list[#set.list + 1] = e
            n = n + 1
          end
        end
      end
      M.variants[name] = set
      if #set.list > 0 then M.any_variants = true end
      return n
    end

    -- A mod's [map]: place, at the start of every battle its where blocks allow, and the
    -- variants of its [sprites] rules.
    function M.load(mod_id, t)
      if type(t) ~= "table" then return end
      for k in pairs(t) do
        if k ~= "place" and k ~= "variants" and k ~= "types" then warn(tostring(mod_id) .. ": [map] " .. tostring(k) .. " is not known; left out") end
      end
      if type(t.place) == "table" then
        M.mods[#M.mods + 1] = { id = mod_id, place = M.prepare(t.place, mod_id) }
      end
      if type(t.types) == "table" then
        local Mt = _G.QM.Maps
        if Mt and Mt.classic then Mt.classic(mod_id, t.types) else warn(tostring(mod_id) .. ": [map] types needs QM.Maps; left out") end
      end
      if type(t.variants) == "table" then
        for name, v in pairs(t.variants) do
          if type(v) == "table" then M.set_variants(name, v.list or {}, v.weight, mod_id) end
        end
      end
    end

    -- Battle start: each mod's [map] objects, once a battle (a save loaded into a battle keeps
    -- the ones it has). A Mazocore run keeps which mods had theirs: the ones behind the squad are
    -- taken off its map, so none left there doesn't mean none were put down.
    function M.battle_start()
      if #M.mods == 0 then return end
      local run = type(player.mazocore) == "table" and player.mazocore or nil
      for _, m in ipairs(M.mods) do
        local id = "map:" .. tostring(m.id)
        local had = run and type(run.qmPlaced) == "table" and run.qmPlaced[id]
        if run then
          run.qmPlaced = type(run.qmPlaced) == "table" and run.qmPlaced or {}
          run.qmPlaced[id] = true
        end
        if not had and #M.objects({ placed = id }) == 0 then M.place_list(m.place, { id = id, by = "allied", side = "allied" }) end
      end
    end

    -- Whether a point is inside a building's footprint (QM.Map.in_building).
    local function buildings_now()
      local out = {}
      for _, o in ipairs(M.occupied()) do
        if o[2] == "building" then out[#out + 1] = o end
      end
      return out
    end
    function M.in_building(x, y)
      for _, o in ipairs(buildings_now()) do
        local b = o[1]
        if x > b[1] and x < b[3] and y > b[2] and y < b[4] then return true end
      end
      return false
    end

    -- The game draws a fortified building's floor about the middle of its plain floor
    -- (drawFiles.lua), so a fortified picture of another size lands off the building: the
    -- box car's (232 x 425 over 109 x 348) by 61.5, 38.5. Each such picture is moved by half
    -- the difference, which centres it, unless a mod has placed it ([sprites] offset).
    M.centred = M.centred or {}
    local function is_image(v)
      local t = type(v)
      return (t == "userdata" or t == "table") and type(v.getWidth) == "function" and type(v.getHeight) == "function"
    end
    -- The game marks a barn, a workshop or a Magdeburg house fortified (fortify) but has no
    -- picture of one, and stops drawing: each is shown as its plain floor (the workshop as the
    -- picture the game ships and never loads).
    function M.fortified_floors()
      for _, name in ipairs({ "barn", "workshop", "magdeburgHouse" }) do
        local key = "fortified_" .. name .. "_floor"
        local plain = rawget(_G, name .. "_floor")
        if rawget(_G, key) == nil and plain ~= nil then
          local file, img = "sprites/fortified_" .. name .. ".png", nil
          local fs = love and love.filesystem
          if fs and fs.getInfo and fs.getInfo(file) then
            local ok, got = pcall(love.graphics.newImage, file)
            if ok then img = got end
          end
          _G[key] = img or plain
        end
      end
    end

    function M.centre_fortified()
      M.fortified_floors()
      local S = _G.QM and _G.QM.Sprites
      if not (S and S.setTransform and S.transformOf) then return end
      for name, fort in pairs(_G) do
        local base = type(name) == "string" and name:match("^fortified_(.+_floor)$")
        local plain = base and rawget(_G, base)
        if plain and fort ~= plain and is_image(fort) and is_image(plain) then
          local now, mine = S.transformOf(fort), M.centred[fort]
          local ours = now == nil or (mine and now.offset[1] == mine[1] and now.offset[2] == mine[2] and now.rotate == 0 and now.flip == nil and now.draw_size == nil)
          if ours then
            if now ~= nil then S.setTransform(fort, nil) end
            local dx = (plain:getWidth() - fort:getWidth()) / 2
            local dy = (plain:getHeight() - fort:getHeight()) / 2
            if dx ~= 0 or dy ~= 0 then
              S.setTransform(fort, { offset = { dx, dy } })
              M.centred[fort] = { dx, dy }
            else
              M.centred[fort] = nil
            end
          end
        end
      end
    end

    -- A save with auras placed: held again.
    function M.loaded()
      local B = _G.QM.Buffs
      for _, l in ipairs(B and B.placed_auras_used and M.LISTS or {}) do
        for _, e in ipairs(type(player[l]) == "table" and player[l] or {}) do
          if type(e) == "table" and e.qmAura then B.placed_auras_used() break end
        end
      end
      -- A map group's pieces too, which aren't marked as placed.
      for _, o in ipairs(M.objects()) do
        if o.entry.qmArt or o.entry.qmDestroyed then M.wrap() break end
      end
      if M.any_variants then M.wrap() end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      -- centre_fortified: a fix to the game's own fortified floors, put in whenever QuarterMaster
      -- loads mods (no mod asks).
      E.on("battle_start", function() M.centre_fortified() M.battle_start() M.loaded() end, "qm:map")
      E.on("game_loaded", function() M.centre_fortified() M.loaded() end, "qm:map")
      -- The game moves its entries; the boxes kept on them are QuarterMaster's.
      E.on("world_moved", function(by)
        for _, l in ipairs(M.LISTS) do
          for _, e in ipairs(type(player[l]) == "table" and player[l] or {}) do
            local b = type(e) == "table" and e.qmBox
            if b then b[1], b[3] = b[1] - by, b[3] - by end
          end
        end
      end, "qm:map")
    end
  end
end
