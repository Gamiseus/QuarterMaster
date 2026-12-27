-- QuarterMaster faction runtime.
-- Applies the factions QuarterMaster compiled from faction.toml files. It runs inside
-- love.load, after vanilla assets, the auto-asset loader and the save have loaded.
-- Everything it changes falls back to vanilla for anything a faction doesn't cover.
-- Lua 5.1 / LuaJIT. All state lives in one table (R) to stay clear of local and upvalue limits.

local R = {
  factions = {},      -- side -> compiled faction
  weapons = {},       -- weapon tag -> definition (reskins and new weapons)
  swaps = {},         -- side -> { vanilla tag -> faction tag }
  pools = {},         -- pool name -> { add = {...}, remove = { tag = true } }
  classes = {},       -- spec -> class definition (allied side)
  hooks = {},         -- list of hook tables from hooks.lua files
  vehicle_names = {}, -- vehicle tag -> display name
  ranks = {},         -- side -> { soldier = {...}, officer = {...}, recruit, cadet }
  intro_lines = {},   -- side -> [intro] lines
  counts = {},
}

-- Weapon lists of the vanilla random pools (v0.5.3b, urb_engine.lua getRandom* functions).
R.VANILLA_POOLS = {
  allied = { fn = "getRandomAlliedGun", list = {"shotgun", "m3", "bar", "sten", "chauchat", "mas36", "stenMKVI", "tommy", "vicker", "m1919", "bren", "m2Carbine", "m2CarbineA1", "m1CarbinePara", "scopedEnfield", "scopedGarand", "scopedSpringfield", "1917", "t22", "t20", "m1941", "matchGarand", "m1Carbine", "m1", "springfield"} },
  allied_sniper = { fn = "getRandomAlliedSniper", list = {"scopedEnfield", "scopedGarand", "scopedSpringfield", "1917"} },
  grunt = { fn = "getRandomGruntGun", list = {"shotgun", "m3", "bar", "tommy", "m1919", "m1CarbinePara", "matchGarand", "m1Carbine", "m1", "springfield"} },
  para = { fn = "getRandomParaGun", list = {"shotgun", "m3", "sten", "stenMKVI", "tommy", "bar", "m1CarbinePara", "scopedGarand", "m1Carbine", "m1"} },
  resistance = { fn = "getRandomResistanceGun", list = {"shotgun", "sten", "bren", "1917", "mas36", "chauchat", "m1Carbine", "scopedEnfield", "mp40", "k98", "g98"} },
  smg = { fn = "getRandomSMG", list = {"m3", "sten", "stenMKVI", "tommy"} },
  axis = { fn = "getRandomGermGun", list = {"k98", "scopedK98", "g43", "mg42", "mg34", "mp40", "stg44", "fg42", "ppsh41", "m38", "g33", "svt40", "vg15", "irstg44", "zb26", "g98"} },
  axis_crew = { fn = "getRandomGermCrewGun", list = {"k98", "mp40", "stg44", "ppsh41", "m38", "vg15"} },
}

-- Vanilla unit tag -> schema variant name, per side.
R.VARIANTS = {
  allied = { allied = "base", sarge = "sarge", para = "para", french = "french", grunt = "grunt" },
  axis = {
    axis = "base", officer = "officer", volks = "volks", ss = "ss", fj = "fj", feld = "feld",
    luft = "luft", jager = "jager", vg = "vg", crew = "crew", frie = "frie",
  },
}

-- Units the game has no tag for, drawn on soldiers QuarterMaster marks (soldier.qmUnit), and the
-- unit each frame they lack comes from.
R.UNIT_FALLBACK = { tank_crew = "grunt" }

-- Magazine sprites the game's addParticle can drop (particlesSystem.lua). Any other name is
-- registered in __qm_mag_sprites, which the magazine patch reads.
R.VANILLA_MAGS = {
  genericMag = true, m3Mag = true, g43Mag = true, mg15Mag = true, ammoBox = true, ammoPan = true,
  barMag = true, brenMag = true, tommyMag = true, m1CarbineMag = true, mp40Mag = true,
  stgMag = true, ppshMag = true,
}

R.STAT_KEYS = { "action", "class", "ammo", "maxAmmo", "range", "damage", "recoil", "bulk", "rof", "rofTime", "jam", "rgCapable" }

function R.log(msg)
  print("[QM][Faction] " .. tostring(msg))
end

-- A problem with a faction's files or code: logged, and kept for the launcher (QM.Log) with
-- the mod of the faction being set up (R.current) or whose hook ran.
function R.warn(msg, mod_id)
  local L = _G.QM and _G.QM.Log
  mod_id = mod_id or (R.current and R.current.mod_id)
  if L and L.warn then L.warn("Faction", tostring(msg), mod_id) else R.log(msg) end
end

function R.try(what, fn, ...)
  local ok, err = pcall(fn, ...)
  if not ok then
    R.warn("ERROR in " .. what .. ": " .. tostring(err))
  end
  return ok
end

function R.rand(n)
  if n < 1 then return 1 end
  if type(randNbr) == "function" then
    local ok, v = pcall(randNbr, n)
    if ok and type(v) == "number" and v >= 1 and v <= n then return v end
  end
  return math.random(1, n)
end

function R.pick(list)
  return list[R.rand(#list)]
end

function R.copy(v, seen)
  if type(v) ~= "table" then return v end
  seen = seen or {}
  if seen[v] then return seen[v] end
  local out = {}
  seen[v] = out
  for k, x in pairs(v) do out[R.copy(k, seen)] = R.copy(x, seen) end
  return out
end

function R.read(path)
  local f = io.open(path, "rb")
  if not f then return nil end
  local bytes = f:read("*a")
  f:close()
  return bytes
end

function R.file_data(root, rel)
  local bytes = R.read(root .. "/" .. rel)
  if not bytes then
    R.warn("missing file " .. root .. "/" .. rel)
    return nil
  end
  local ok, fd = pcall(love.filesystem.newFileData, bytes, rel:match("[^/]+$") or rel)
  if ok then return fd end
  R.warn("can't read " .. rel .. ": " .. tostring(fd))
  return nil
end

function R.image(root, rel)
  local fd = R.file_data(root, rel)
  if not fd then return nil end
  local ok, img = pcall(love.graphics.newImage, fd)
  if ok and img then return img end
  R.warn("can't load image " .. rel .. ": " .. tostring(img))
  return nil
end

function R.sound(root, rel, mode)
  local fd = R.file_data(root, rel)
  if not fd then return nil end
  local ok, src = pcall(love.audio.newSource, fd, mode or "static")
  if ok and src then return src end
  R.warn("can't load sound " .. rel .. ": " .. tostring(src))
  return nil
end

function R.ext(rel)
  return (rel:match("%.([^%./]+)$") or ""):lower()
end

-- A choice in the launcher can give a game file to another mod or back to the game; the
-- faction then leaves it alone. `key` is the global's name, or "folder/stem" for a voice.
function R.left_out(f, key)
  return type(f.excluded) == "table" and f.excluded[key] == true
end

-- Sets the image or sound global `name` to the faction's file `rel`. The file is also
-- registered with the asset loader, so a later load of the game's own path gives it too.
function R.set_asset(f, name, value, rel, folder)
  if type(_G.__qm_asset_override) == "function" then
    pcall(_G.__qm_asset_override, name, value, f.root .. "/" .. rel, "faction:" .. f.id,
      (folder or "sprites") .. "/" .. name:lower())
  end
  rawset(_G, name, value)
end

-- Replaces a sound global, keeping the old one's stream/static mode, looping and volume.
-- With `f`, the faction's file is registered as an asset override too.
function R.replace_sound(name, root, rel, f)
  local old = rawget(_G, name)
  local mode, looping, volume = "static", false, nil
  if type(old) == "userdata" then
    pcall(function() mode = old:getType() or mode end)
    pcall(function() looping = old:isLooping() end)
    pcall(function() volume = old:getVolume() end)
  end
  local src = R.sound(root, rel, mode)
  if not src then return false end
  if looping then pcall(function() src:setLooping(true) end) end
  if volume then pcall(function() src:setVolume(volume) end) end
  if f then
    R.set_asset(f, name, src, rel, "sounds")
  else
    rawset(_G, name, src)
  end
  return true
end

-- A global that returns a random member of `list` every time it is read.
function R.sound_pool(name, list)
  if #list == 1 then
    rawset(_G, name, list[1])
  elseif type(_G.__qm_register_pool) == "function" then
    _G.__qm_register_pool(name, list)
  else
    rawset(_G, name, list[1])
  end
end

---------------------------------------------------------------------------------------------
-- Loading each faction's content
---------------------------------------------------------------------------------------------

-- own_size: a frame drawn at its file's size, centred where the game's frame is drawn (the
-- game's frame's box; the place keys of a [sprites] rule).
function R.own_size_rule(img, game)
  local S = _G.QM and _G.QM.Sprites
  local ok, w, h = pcall(function()
    if S and S.rawSize then return S.rawSize(img) end
    return img:getWidth(), img:getHeight()
  end)
  local okg, gw, gh = pcall(function() return game:getWidth(), game:getHeight() end)
  if not (ok and okg and w and gw) then return nil end
  return { draw_size = { w, h }, offset = { (gw - w) / 2, (gh - h) / 2 } }
end

-- A frame worn from another unit: drawn at the size of the game's frame it was made for (`box`,
-- that unit's), centred in this unit's; nil when the two are the same size.
function R.worn_rule(box, game)
  local okg, gw, gh = pcall(function() return game:getWidth(), game:getHeight() end)
  if not (box and okg and gw) or (box[1] == gw and box[2] == gh) then return nil end
  return { draw_size = { box[1], box[2] }, offset = { (gw - box[1]) / 2, (gh - box[2]) / 2 } }
end

function R.load_frames(f)
  local n = 0
  local own = {}
  for _, name in ipairs(f.own_size or {}) do own[name] = true end
  local sizes, sized = {}, 0
  -- The game's frames worn frames were made for, measured before any is replaced.
  local worn, boxes = type(f.worn_from) == "table" and f.worn_from or {}, {}
  for _, from in pairs(worn) do
    local g = rawget(_G, from)
    local ok, w, h = pcall(function() return g:getWidth(), g:getHeight() end)
    if ok and w then boxes[from] = { w, h } end
  end
  for tag, frames in pairs(f.frames or {}) do
    for frame, rel in pairs(frames) do
      local name = tag .. "_" .. frame
      local img = not R.left_out(f, name) and R.image(f.root, rel)
      if img then
        local game = rawget(_G, name)
        -- A launcher's pose frame (<pose>_bazooka) is new: it is shown at the size of the
        -- unit's frame of that state.
        local stood = game == nil and rawget(_G, tag .. "_" .. (frame:match("^[^_]+_(.+)$") or "")) or nil
        -- A unit the game has no tag for (tank_crew) is shown at the size of the unit it falls
        -- back to; a bailout frame at the size of the unit's idle frame.
        local back = R.UNIT_FALLBACK[tag]
        if game == nil and stood == nil and back then stood = rawget(_G, back .. "_" .. frame) end
        if game == nil and stood == nil and frame == "bailout" then
          stood = rawget(_G, tag .. "_idle") or (back and rawget(_G, back .. "_idle"))
        end
        R.set_asset(f, name, img, rel)
        if stood ~= nil and type(_G.__qm_sprite_inherit) == "function" then
          _G.__qm_sprite_inherit(stood, img, name)
        end
        n = n + 1
        local ruled = f.sprite_sizes and f.sprite_sizes[name]
        local rule
        if own[name] and not ruled then
          -- A frame the game has none of (tank_crew's): in the box of the one it stands in for.
          local box = game or stood
          rule = box and R.own_size_rule(img, box)
        elseif worn[name] and not ruled then
          rule = game and R.worn_rule(boxes[worn[name]], game)
        end
        if rule then
          sizes[name] = rule
          sized = sized + 1
        end
      end
    end
  end
  R.counts.frames = (R.counts.frames or 0) + n
  if sized > 0 then
    if type(_G.__qm_sprite_rules) == "function" then
      _G.__qm_sprite_rules("faction:" .. f.id, sizes, f.mod_id)
    else
      R.log("this QuarterMaster has no sprite sizes; own_size and worn frames keep the game frame's size")
    end
  end
end

function R.load_sprites_and_sounds(f)
  for name, rel in pairs(f.sprites or {}) do
    local img = not R.left_out(f, name) and R.image(f.root, rel)
    if img then
      -- One the game loads only later (the battle's ground) is taken when it does.
      local later = type(_G.__qm_game_file_size) == "function" and _G.__qm_game_file_size("sprites/" .. name)
      if rawget(_G, name) == nil and not later then
        R.log("sprite " .. name .. " is not a vanilla sprite; it is set anyway")
      end
      R.set_asset(f, name, img, rel)
    end
  end
  for name, rel in pairs(f.sounds or {}) do
    if not R.left_out(f, name) then
      R.replace_sound(name, f.root, rel, f)
    end
  end
  -- Sizes go to the [sprites] size rules, which are applied once the game has loaded. An
  -- image the player gave back to another mod or the game keeps that one's size.
  local sizes, n = {}, 0
  for name, rule in pairs(f.sprite_sizes or {}) do
    if not (f.sprites and f.sprites[name] and R.left_out(f, name)) then
      sizes[name] = rule
      n = n + 1
    end
  end
  if n > 0 then
    if type(_G.__qm_sprite_rules) == "function" then
      _G.__qm_sprite_rules("faction:" .. f.id, sizes, f.mod_id)
    else
      R.log("this QuarterMaster has no sprite sizes; the faction's sizes are left out")
    end
  end
  R.load_sprite_variants(f)
end

-- [sprites] variants: other images for the map objects drawn with a game image (QM.Map picks
-- one for each), each file the faction's image under its file's name.
function R.load_sprite_variants(f)
  if type(f.sprite_variants) ~= "table" or next(f.sprite_variants) == nil then return end
  local M = _G.QM and _G.QM.Map
  if not (M and M.set_variants) then
    R.log("this QuarterMaster has no QM.Map; the faction's variants are left out")
    return
  end
  for name, set in pairs(f.sprite_variants) do
    local list = {}
    for _, v in ipairs(set.list or {}) do
      local e = { weight = v.weight, where = v.where }
      for _, k in ipairs({ "file", "floor", "roof", "destroyed" }) do
        if type(v[k]) == "string" then
          local to = k == "file" and "image" or k
          e[to] = R.image(f.root, v[k]) or nil
          e[to .. "_key"] = f.id .. ":" .. v[k]
        end
      end
      list[#list + 1] = e
    end
    M.set_variants(name, list, set.weight, "faction:" .. f.id)
  end
end

-- [ranks]: the names soldierRankTell gives the faction's side.
function R.load_ranks(f)
  if not f.ranks then return end
  R.ranks[f.replaces] = f.ranks
  -- Read by the promotion patch; a missing rank keeps the game's gain.
  local gains = f.ranks.promotion_skill
  if f.replaces == "allied" and type(gains) == "table" and #gains > 0 then
    _G.__qm_promotion_skill = gains
  end
  local title = f.ranks.sarge
  if f.replaces ~= "allied" or type(title) ~= "string" then return end
  _G.__qm_sarge_title = title
  -- The game's texts that name him, unless the faction's [text] set them.
  for _, key in ipairs({ "mnb2CallSarge", "oneSargeTxt", "perkText6" }) do
    if not (f.text and f.text[key]) and type(rawget(_G, key)) == "string" then
      rawset(_G, key, _G.__qm_sarge_text(rawget(_G, key)))
    end
  end
end

-- [intro]: read by the intro patches in drawFiles.lua.
function R.load_intro(f)
  local i = f.intro
  if type(i) ~= "table" then return end
  if f.replaces == "allied" then
    if i.date then _G.__qm_intro_date = i.date end
    if i.unit then _G.__qm_intro_unit = i.unit end
    local S = _G.QM and _G.QM.Strings
    if type(i.years) == "table" and S and S.setYears then S.setYears(i.years[1], i.years[2]) end
  end
  if type(i.lines) == "table" and #i.lines > 0 then R.intro_lines[f.replaces] = i.lines end
end

-- The first screen's lines: the Allied faction's, then the German one's.
function R.collect_intro_lines()
  local list = {}
  for _, side in ipairs({ "allied", "axis" }) do
    for _, l in ipairs(R.intro_lines[side] or {}) do list[#list + 1] = l end
  end
  if #list > 0 then _G.__qm_intro_lines = list end
end

-- The Sarge's title in a text: "Sarge", "SARGE" and the word "sarge" become the faction's.
_G.__qm_sarge_text = function(s)
  local t = rawget(_G, "__qm_sarge_title")
  if type(t) ~= "string" or type(s) ~= "string" then return s end
  local function lit(x) return (x:gsub("%%", "%%%%")) end
  s = s:gsub("SARGE", lit(t:upper()))
  s = s:gsub("Sarge", lit(t))
  s = s:gsub("%f[%a]sarge%f[%A]", lit(t:lower()))
  return s
end

-- Is this soldier the Sarge? By the game's name or the faction's title, so a Sarge from a save
-- made before the faction (or with another title) is still the one Sarge.
_G.__qm_is_sarge = function(d)
  if type(d) ~= "table" then return false end
  local t = rawget(_G, "__qm_sarge_title")
  return d.name == "Sarge" or (type(t) == "string" and d.name == t)
end

function R.wrap_ranks()
  if next(R.ranks) == nil then return end
  if type(rawget(_G, "soldierRankTell")) ~= "function" then
    R.log("soldierRankTell not found; rank names skipped")
    return
  end
  R.wrap("soldierRankTell", function(orig) return function(soldier, ...)
    local r = type(soldier) == "table" and R.ranks[soldier.faction or "allied"]
    if r then
      local officer = soldier.spec == "officer"
      local list
      if officer then list = r.officer else list = r.soldier end
      list = list or {}
      local name
      if soldier.rank == nil then
        if officer then name = r.cadet else name = r.recruit end
        name = name or list[1]
      elseif type(soldier.rank) == "number" then
        name = list[soldier.rank + 1]
      end
      if name then return name end
    end
    return orig(soldier, ...)
  end end)
end

-- [resources]: each <faction id>:<key> (and the key alone when no other resource has it); a
-- soldier resource is kept by the faction's own side's soldiers unless it names a side, or by
-- both sides' when the file holds both.
function R.load_resources(f)
  if type(f.resources) ~= "table" or next(f.resources) == nil then return end
  local M = _G.QM and _G.QM.Resources
  if not M then R.log("this QuarterMaster has no QM.Resources; the faction's resources are left out") return end
  local other = R.factions[f.replaces == "axis" and "allied" or "axis"]
  M.load(f.id, f.resources, not (other and other.mod_id == f.mod_id) and f.replaces or nil)
end

-- [bodies]: a unit's size in play, on the faction's own side unless an entry names one.
function R.load_bodies(f)
  if next(f.bodies or {}) then _G.QM.Bodies.load(f.id, f.bodies, f.replaces) end
end

-- [soldiers]: what a unit's soldiers are made with, as [bodies].
function R.load_soldiers(f)
  if next(f.soldiers or {}) then _G.QM.Soldiers.load(f.id, f.soldiers, f.replaces) end
end

-- [buffs]: defined with QM.Buffs before the weapons and skills that give them; a class's buff
-- is held by every soldier of the class on the faction's side.
function R.load_buffs(f)
  local B = _G.QM and _G.QM.Buffs
  if not B then return end
  for id, def in pairs(f.buffs or {}) do
    -- A faction's buff is held by its own side's soldiers unless held_by names a side.
    if type(def.held_by) == "table" and def.held_by.side == nil then def.held_by.side = f.replaces end
    B.define(id, def)
  end
  for spec, c in pairs(f.classes or {}) do
    if c.buff then B.class(spec, c.buff, f.replaces) end
  end
end

-- [strings]: text the game draws, replaced where it is drawn (QM.Strings).
function R.apply_strings(f)
  local S = _G.QM and _G.QM.Strings
  if S and f.strings and next(f.strings) then S.load(f.id, f.strings) end
end

function R.apply_text(f)
  local text = f.text or {}
  -- Partial class strings first, so a whole string from [text] wins.
  for key, value in pairs(text) do
    local base, part = key:match("^(.-)::(%a+)$")
    if base then
      local cur = rawget(_G, base)
      if type(cur) ~= "string" then cur = "" end
      local name, rest = cur:match("^([^,]*),%s*(.*)$")
      if not name then name, rest = cur, "" end
      if part == "name" then
        rawset(_G, base, rest ~= "" and (value .. ", " .. rest) or value)
      elseif part == "description" then
        rawset(_G, base, name ~= "" and (name .. ", " .. value) or value)
      end
    end
  end
  for key, value in pairs(text) do
    if not key:find("::", 1, true) then
      rawset(_G, key, value)
    end
  end
end

-- The pictures of a beam, tracer or casing table, by their full paths.
function R.look(f, t)
  if type(t) ~= "table" then return t end
  local out = {}
  for k, v in pairs(t) do
    if (k == "tracer" or k == "casing") and type(v) == "table" and v.image then
      out[k] = { image_file = f.root .. "/" .. v.image, scale = v.scale, colour = v.colour }
    else out[k] = v end
  end
  return out
end

function R.load_weapons(f)
  for _, w in ipairs(f.weapons or {}) do
    local tag = w.tag
    local def = { mode = w.mode, based_on = w.based_on, stats = w.stats or {}, faction = f.id }
    if w.name then
      -- The game's list of names: the squad screen's title, ground loot and letters.
      local ok, names = pcall(require, "includes/weaponNames")
      if ok and type(names) == "table" then names[tag] = w.name end
    end
    -- Behaviour ([weapon_kinds] and the weapon's own keys, already merged): QM.Weapons keeps it
    -- by tag, and the weapon hooks in the game's code read it there.
    local b = w.behaviour
    if type(b) == "table" and next(b) ~= nil then
      local W = _G.QM and _G.QM.Weapons
      if W and W.set then W.set(tag, R.look(f, b), f.mod_id) else R.log("weapon " .. tag .. ": this QuarterMaster has no QM.Weapons; its behaviour is left out") end
    end
    if w.top and not R.left_out(f, "top_" .. tag) then
      local img = R.image(f.root, w.top)
      if img then R.set_asset(f, "top_" .. tag, img, w.top) end
    end
    if w.side and not R.left_out(f, "side_" .. tag) then
      local img = R.image(f.root, w.side)
      if img then R.set_asset(f, "side_" .. tag, img, w.side) end
    end
    if w.mode == "new" then
      -- Fall back to the base weapon's look.
      if rawget(_G, "top_" .. tag) == nil then rawset(_G, "top_" .. tag, rawget(_G, "top_" .. w.based_on)) end
      if rawget(_G, "side_" .. tag) == nil then rawset(_G, "side_" .. tag, rawget(_G, "side_" .. w.based_on)) end
      if rawget(_G, "weaponText_" .. tag) == nil then rawset(_G, "weaponText_" .. tag, tag) end
    end
    if w.sounds and #w.sounds > 0 then
      local list = {}
      for _, rel in ipairs(w.sounds) do
        local src = R.sound(f.root, rel, "static")
        if src then list[#list + 1] = src end
      end
      if #list > 0 then
        def.sound = "__qmf_" .. f.id .. "_" .. tag .. "_fire"
        R.sound_pool(def.sound, list)
        if w.sound_most and _G.QM.Sounds then _G.QM.Sounds.limit(list, w.sound_most) end
      end
    end
    if w.sound_name and not def.sound then
      if _G[w.sound_name] == nil then
        R.warn("weapon " .. tag .. ": sound " .. w.sound_name .. " is not loaded; the base weapon's sound is kept")
      elseif w.sound_most and _G.QM.Sounds then
        -- A copy of its own to count: other weapons with this sound keep theirs.
        local own = _G[w.sound_name]:clone()
        def.sound = "__qmf_" .. f.id .. "_" .. tag .. "_fire"
        rawset(_G, def.sound, own)
        _G.QM.Sounds.limit({ own }, w.sound_most)
      else
        def.sound = w.sound_name
      end
    end
    if w.mode == "reskin" and def.sound then
      -- Read by the tag-sound patch for weapons whose sound vanilla picks by tag.
      _G.__qm_sound_by_tag = _G.__qm_sound_by_tag or {}
      _G.__qm_sound_by_tag[tag] = true
    end
    if w.mag_file then
      local img = R.image(f.root, w.mag_file)
      if img then
        def.mag = "__qmf_" .. f.id .. "_" .. tag .. "_mag"
        rawset(_G, def.mag, img)
      end
    elseif w.mag_name then
      def.mag = w.mag_name
    end
    if def.mag and not R.VANILLA_MAGS[def.mag] then
      if rawget(_G, def.mag) == nil then
        R.warn("weapon " .. tag .. ": magazine sprite " .. def.mag .. " is not loaded; the base weapon's magazine is kept")
        def.mag = nil
      else
        _G.__qm_mag_sprites = _G.__qm_mag_sprites or {}
        _G.__qm_mag_sprites[def.mag] = true
      end
    end
    R.weapons[tag] = def
  end
  for from, to in pairs(f.spawn_swap or {}) do
    R.swaps[f.replaces] = R.swaps[f.replaces] or {}
    R.swaps[f.replaces][from] = to
    R.swap_any = true
  end
  for name, edit in pairs(f.pools or {}) do
    local P = _G.QM and _G.QM.Pools
    if P and P.ITEM[name] ~= nil then
      -- An item pool: QM.Pools keeps it, and the game's lists go through it.
      P.edit(name, edit)
    else
      local p = R.pools[name] or { add = {}, remove = {}, weights = {} }
      for _, t in ipairs(edit.add or {}) do p.add[#p.add + 1] = t end
      for _, t in ipairs(edit.remove or {}) do p.remove[t] = true end
      for t, n in pairs(edit.weights or {}) do p.weights[t] = n end
      if edit.only then p.only = edit.only end
      R.pools[name] = p
    end
  end
end

function R.load_classes(f)
  for spec, cls in pairs(f.classes or {}) do
    R.classes[spec] = cls
    if cls.icon then
      local img = R.image(f.root, cls.icon)
      if img then
        -- An icon of another resolution is shown at the size of the one it replaces (one of
        -- another shape whole inside it, centred).
        if type(_G.__qm_sprite_inherit) == "function" then
          _G.__qm_sprite_inherit(rawget(_G, "spec_" .. spec), img, "spec_" .. spec, true)
        end
        rawset(_G, "spec_" .. spec, img)
      end
    end
  end
end

-- Its [voices] as sound lines (QM.Sounds), one for each game voice line or numbered set the
-- folder has recordings for (the checker works out which, by the game's file names): each play
-- picks one of its recordings. A number of a set the player gave to another mod or the game is
-- left to it.
function R.load_voices(f)
  local Snd = _G.QM and _G.QM.Sounds
  if not (Snd and Snd.line) then
    R.log("voices need QuarterMaster's sound lines; voices skipped")
    return
  end
  local n = 0
  for _, dir in ipairs(f.voices or {}) do
    for _, l in ipairs(dir.lines or {}) do
      local except, keep = {}, true
      if (l.count or 0) > 0 then
        for i = 1, l.count do
          if R.left_out(f, dir.vanilla_dir .. "/" .. l.file .. i) then except[#except + 1] = l.name .. i end
        end
        keep = #except < l.count
      else
        keep = not R.left_out(f, dir.vanilla_dir .. "/" .. l.file)
      end
      if keep then
        local files = {}
        for _, rel in ipairs(l.files or {}) do files[#files + 1] = { path = f.root .. "/" .. rel, weight = 1 } end
        Snd.line(f.id .. ":voices/" .. l.name, { files = files, replaces = { l.name }, except = except }, "faction:" .. f.id, f.mod_id)
        n = n + ((l.count or 0) > 0 and (l.count - #except) or 1)
      end
    end
  end
  R.counts.voices = (R.counts.voices or 0) + n
end

-- Its [sound_lines], after its voices, so a line holds over the voices for the same sound.
function R.load_sound_lines(f)
  local Snd = _G.QM and _G.QM.Sounds
  if f.sound_lines and Snd and Snd.line then
    local ids = {}
    for id in pairs(f.sound_lines) do ids[#ids + 1] = id end
    table.sort(ids)
    for _, id in ipairs(ids) do
      local def = f.sound_lines[id]
      local files = {}
      for _, x in ipairs(def.files or {}) do
        local rel = type(x) == "table" and x.file or x
        files[#files + 1] = { path = f.root .. "/" .. tostring(rel), weight = type(x) == "table" and x.weight or 1 }
      end
      Snd.line(f.id .. ":" .. id, { files = files, replaces = def.replaces, most = def.most }, "faction:" .. f.id, f.mod_id)
    end
  end
end

function R.load_vehicles(f)
  for _, v in ipairs(f.vehicles or {}) do
    for global, rel in pairs(v.parts or {}) do
      local img = not R.left_out(f, global) and R.image(f.root, rel)
      if img then
        if rawget(_G, global) == nil then
          R.log("vehicle sprite " .. global .. " is not a vanilla sprite; it is set anyway")
        end
        R.set_asset(f, global, img, rel)
      end
    end
    -- Its wreck where the game leaves another vehicle's (the m20 the greyHound's): its own.
    local VQ = _G.QM and _G.QM.Vehicles
    local husk = v.tag .. "_husk"
    if v.parts and v.parts[husk] and VQ and VQ.HUSKS and VQ.HUSKS[v.tag] and rawget(_G, husk) ~= nil then
      VQ.set(v.tag, { wreck = husk })
    end
    if v.debris and #v.debris > 0 then
      local imgs, rels = {}, {}
      for _, rel in ipairs(v.debris) do
        local img = R.image(f.root, rel)
        if img then
          imgs[#imgs + 1] = img
          rels[#rels + 1] = rel
        end
      end
      if #imgs > 0 then
        local i, first, sized = 1, {}, 0
        while rawget(_G, v.tag .. "_debris" .. i) ~= nil do
          local name, k = v.tag .. "_debris" .. i, ((i - 1) % #imgs) + 1
          if not R.left_out(f, name) then
            first[k] = first[k] or rawget(_G, name)
            R.set_asset(f, name, imgs[k], rels[k])
          end
          i = i + 1
        end
        -- One image, one size: each is shown at the size of the first piece it replaces.
        local S = _G.QM and _G.QM.Sprites
        for k, old in pairs(first) do
          if S and S.matchSize then S.matchSize(imgs[k], old) end
          sized = math.max(sized, k)
        end
        if i == 1 then
          for k, img in ipairs(imgs) do
            local name = v.tag .. "_debris" .. k
            if not R.left_out(f, name) then R.set_asset(f, name, img, rels[k]) end
          end
        end
        -- The pieces of other vehicles' its wreck throws (a landMattress throws the m5's): its own.
        if VQ and VQ.set_debris then VQ.set_debris(v.tag, imgs, sized) end
      end
    end
    if v.name then R.vehicle_names[v.tag] = v.name end
    -- Numbers, deflection and swap: QM.Vehicles sets them as the vehicle spawns. So it does the
    -- call signs of a vehicle the game gives none.
    local VQ = _G.QM and _G.QM.Vehicles
    local call_signs = not v.spawner and v.call_signs and #v.call_signs > 0 and v.call_signs or nil
    if VQ and (v.stats or v.scale or v.deflect or v.deflect_behind or v.damage_from or v.swap or v.overlays or v.fires
      or v.turrets or v.dismounts or v.fixed_gun ~= nil or call_signs or v.machine_gun or v.main_gun) then
      VQ.set(v.tag, { stats = v.stats, scale = v.scale, deflect = v.deflect,
        deflect_behind = v.deflect_behind, damage_from = v.damage_from, swap = v.swap, overlays = R.overlays(f, v.overlays),
        fires = v.fires, muzzle = v.muzzle, turrets = R.turrets(f, v.turrets), dismounts = v.dismounts,
        fixed_gun = v.fixed_gun, call_signs = call_signs,
        machine_gun = R.look(f, v.machine_gun), main_gun = v.main_gun })
    end
    if v.spawner and v.call_signs and #v.call_signs > 0 then
      R.wrap_spawner(v.spawner, v.tag, v.call_signs)
    end
  end
end

-- Puts `make(orig)` in place of the game function `name`. QuarterMaster's startup code
-- keeps the wrapper, so it is put back when another mod replaces the function later.
function R.wrap(name, make)
  local wrap = rawget(_G, "__qm_wrap")
  if type(wrap) == "function" then return wrap(name, make) end
  rawset(_G, name, make(rawget(_G, name)))
end

-- Gives a freshly spawned vehicle one of the faction's call signs.
function R.wrap_spawner(fn_name, tag, call_signs)
  if type(rawget(_G, fn_name)) ~= "function" then
    R.log(fn_name .. " not found; call signs for " .. tag .. " skipped")
    return
  end
  R.wrap(fn_name, function(orig) return function(...)
    local vehicles = type(player) == "table" and player.deployedVehicles
    local before = type(vehicles) == "table" and #vehicles or 0
    local result = orig(...)
    vehicles = type(player) == "table" and player.deployedVehicles
    if type(vehicles) == "table" then
      for i = #vehicles, before + 1, -1 do
        local v = vehicles[i]
        if type(v) == "table" and v.tag == tag then v.callSign = R.pick(call_signs) end
      end
    end
    return result
  end end)
end

function R.load_hooks(f)
  if not f.hooks then return end
  local path = f.root .. "/" .. f.hooks
  local src = R.read(path)
  if not src then
    R.warn("missing hooks file " .. path)
    return
  end
  local compile = loadstring or load
  local chunk, err = compile(src, "@" .. path)
  if not chunk then
    R.warn("hooks.lua of " .. f.id .. " doesn't compile: " .. tostring(err))
    return
  end
  local ok, tbl = pcall(chunk)
  if not ok then
    R.warn("hooks.lua of " .. f.id .. " failed: " .. tostring(tbl))
    return
  end
  if type(tbl) ~= "table" then
    R.warn("hooks.lua of " .. f.id .. " must return a table of functions")
    return
  end
  tbl.__faction = f
  R.hooks[#R.hooks + 1] = tbl
end

function R.call_hooks(name, ...)
  for _, h in ipairs(R.hooks) do
    local fn = h[name]
    if type(fn) == "function" then
      R.current = h.__faction
      R.try(h.__faction.id .. " hooks." .. name, fn, ...)
      R.current = nil
    end
  end
end

---------------------------------------------------------------------------------------------
-- Wrapping vanilla functions
---------------------------------------------------------------------------------------------

-- The soldier carrying a weapon table, if it is already on the field.
function R.owner_of(weapon)
  local troops = type(player) == "table" and player.deployedTroops
  if type(troops) ~= "table" then return nil end
  for i = #troops, 1, -1 do
    local t = troops[i]
    if type(t) == "table" and t.weapon == weapon then return t end
  end
  return nil
end

function R.swap_for(weapon, tag)
  local owner = nil
  local looked = false
  for side, map in pairs(R.swaps) do
    local to = map[tag]
    if to then
      if not looked then
        owner = R.owner_of(weapon)
        looked = true
      end
      if not (owner and owner.faction and owner.faction ~= side) then
        return to
      end
    end
  end
  return nil
end

function R.apply_weapon(weapon, def)
  local stats = def.stats
  for _, k in ipairs(R.STAT_KEYS) do
    if stats[k] ~= nil then weapon[k] = stats[k] end
  end
  if stats.maxAmmo ~= nil and stats.ammo == nil then weapon.ammo = stats.maxAmmo end
  if def.sound then weapon.sound = def.sound end
  if def.mag then weapon.magSprite = def.mag end
end

function R.wrap_weapon_creator()
  if type(rawget(_G, "weaponCreator")) ~= "function" then
    R.log("weaponCreator not found; weapon changes skipped")
    return
  end
  R.wrap("weaponCreator", function(orig) return function(weapon, tag, ...)
    if type(weapon) ~= "table" then return orig(weapon, tag, ...) end
    local t = tag
    if R.swap_any and type(t) == "string" then
      t = R.swap_for(weapon, t) or t
    end
    local def = R.weapons[t]
    local result
    if def and def.mode == "new" then
      result = orig(weapon, def.based_on, ...)
      weapon.tag = t
    else
      result = orig(weapon, t, ...)
    end
    if def then R.apply_weapon(weapon, def) end
    if #R.hooks > 0 then R.call_hooks("on_weapon_created", weapon, t) end
    return result
  end end)
  -- A German sniper's rifle is made past weaponCreator (includes/weapons.lua): made once more
  -- through it, so a swap or a faction's numbers reach it.
  local W = package.loaded["includes/weapons"]
  if type(W) == "table" and type(W.equipGermanSniper) == "function" and not R.sniper_wrapped then
    R.sniper_wrapped = true
    local equip = W.equipGermanSniper
    W.equipGermanSniper = function(weapon, ...)
      equip(weapon, ...)
      if type(weapon) == "table" and weapon.tag then weaponCreator(weapon, weapon.tag) end
    end
  end
end

function R.wrap_pools()
  for name, edit in pairs(R.pools) do
    local vp = R.VANILLA_POOLS[name]
    if vp and type(rawget(_G, vp.fn)) == "function" then
      -- The faction's pool: the game's weapons it keeps, then the ones it adds.
      local list, kept = {}, 0
      for _, t in ipairs(vp.list) do
        if not edit.remove[t] then
          list[#list + 1] = t
          kept = kept + 1
        end
      end
      for _, t in ipairs(edit.add) do list[#list + 1] = t end
      local added = #edit.add
      -- With only or weights, the pool is a list of its own: drawn from it alone.
      local fixed = nil
      if edit.only or next(edit.weights or {}) ~= nil then
        local P = _G.QM and _G.QM.Pools
        if P then
          P.edits["faction:" .. name] = { add = edit.add, remove = edit.remove, weights = edit.weights or {}, only = edit.only }
          fixed = P.apply("faction:" .. name, vp.list)
        end
      end
      R.wrap(vp.fn, function(orig) return function(...)
        if fixed and #fixed > 0 then return fixed[R.rand(#fixed)] end
        if #list == 0 then return orig(...) end
        -- An added weapon comes up as often as it would in the faction's own list.
        if added > 0 and R.rand(added + kept) <= added then
          return edit.add[R.rand(added)]
        end
        -- Otherwise ask the function that was there: the game's, or another mod's version
        -- of it, so that mod's weapons stay in the pool. A removed weapon is drawn again.
        for _ = 1, 8 do
          local ok, tag = pcall(orig, ...)
          if not ok then break end
          if tag ~= nil and not edit.remove[tag] then return tag end
        end
        return R.pick(list)
      end end)
    end
  end
end

function R.wrap_spec_click()
  if type(rawget(_G, "specClick")) ~= "function" then
    R.log("specClick not found; class weapons and bonuses skipped")
    return
  end
  R.wrap("specClick", function(orig) return function(spec, ...)
    local cls = R.classes[spec]
    if not cls or (not cls.bonus and not cls.start_weapon) then
      return orig(spec, ...)
    end
    local dude = nil
    if type(convertedId) == "function" and type(player) == "table" and player.deployedTroops then
      local ok, idx = pcall(convertedId, specID)
      if ok and idx and idx ~= -1 then dude = player.deployedTroops[idx] end
    end
    local snap = nil
    if dude and cls.bonus then
      snap = {
        speed = dude.speed, skill = dude.skill, maxHealth = dude.maxHealth, health = dude.health,
        hthDamage = dude.hthDamage, detectRange = dude.detectRange, mineDetectRange = dude.mineDetectRange,
      }
    end
    local result = orig(spec, ...)
    if dude and dude.spec == spec then
      if snap then
        for k, v in pairs(snap) do dude[k] = v end
        local b = cls.bonus
        if b.speed and dude.speed then dude.speed = dude.speed + b.speed end
        if b.skill and dude.skill then dude.skill = dude.skill + b.skill end
        if b.max_health and dude.maxHealth then
          dude.maxHealth = dude.maxHealth + b.max_health
          if dude.health then dude.health = dude.health + b.max_health end
        end
        if b.hth_damage and dude.hthDamage then dude.hthDamage = dude.hthDamage + b.hth_damage end
        if b.detect_range and dude.detectRange then dude.detectRange = dude.detectRange * b.detect_range end
        if b.mine_detect_range and dude.mineDetectRange then dude.mineDetectRange = dude.mineDetectRange * b.mine_detect_range end
      end
      if cls.start_weapon and type(dude.weapon) == "table" then
        if dude.primarySwap and dude.primarySwap ~= "" then
          -- Carrying an anti-tank rifle: the class weapon waits in primarySwap.
          dude.primarySwap = cls.start_weapon
        else
          _G.weaponCreator(dude.weapon, cls.start_weapon)
        end
      end
    end
    return result
  end end)
end

-- [standard_issue]: the Standardization battle condition. As the battle starts the game asks
-- nonStandard(weapon) about each Allied soldier's and gives those on its list of foreign guns an M1
-- or, a gunner, a BAR; the list is the game's own, so it takes a faction's weapons of those tags
-- too. While the condition holds, a soldier keeps what the faction calls standard (keep, his
-- class's start weapon, unlocks and issue); any other gun on the list, and the training
-- Springfield, becomes his class's issue, or the default one.
function R.wrap_standard_issue(f)
  local si = f.standard_issue
  if not si or f.replaces ~= "allied" then return end
  local keep = {}
  for _, t in ipairs(si.keep or {}) do keep[t] = true end
  local by_class = si.classes or {}
  local function standard(dude, tag)
    local cls = (f.classes or {})[dude.spec] or {}
    if keep[tag] or tag == cls.start_weapon or tag == (by_class[dude.spec] or si.default) then return true end
    for _, t in ipairs(cls.unlocks or {}) do if t == tag then return true end end
    return false
  end
  -- The game then turns every Springfield still in hand into an M1: it asks this first.
  _G.__qm_keeps_springfield = function(dude) return standard(dude, "springfield") end
  R.wrap("nonStandard", function(orig) return function(gun, ...)
    local p = rawget(_G, "player")
    if type(gun) ~= "table" or type(p) ~= "table" or (tonumber(p.bcModStandard) or 0) <= 0 then return orig(gun, ...) end
    local training = gun.tag == "springfield"
    if not training and not orig(gun, ...) then return false end
    local dude
    for _, d in ipairs(p.deployedTroops or {}) do if d.weapon == gun then dude = d break end end
    if not dude or dude.spec == "intel" then return orig(gun, ...) end
    local issue = by_class[dude.spec] or si.default
    if standard(dude, gun.tag) then return false end
    if not issue then return orig(gun, ...) end
    -- Given here, and called standard, so the game doesn't hand out its own on top.
    _G.weaponCreator(gun, issue)
    return false
  end end)
end

-- [names] units: the function the game names each of these units with (createGrunt,
-- createPara). The french unit's is frenchNamer, under names.french.
R.UNIT_NAMERS = { grunt = "firstNamer", para = "batiseurAirborne" }

function R.make_name(pool)
  local last = R.pick(pool.last)
  if pool.format == "full" and pool.first and #pool.first > 0 then
    return R.pick(pool.first) .. " " .. last
  end
  return string.char(64 + R.rand(26)) .. ". " .. last
end

function R.wrap_names(f)
  local names = f.names
  if not names then return end
  if f.replaces == "axis" then
    -- German soldiers are nameless in vanilla; only the enemy commander has a name.
    if names.soldiers then
      local pool = names.soldiers
      R.wrap("germNamer", function() return function() return R.make_name(pool) end end)
    end
    return
  end
  if names.soldiers then
    local pool = names.soldiers
    for _, fn_name in ipairs({ "firstNamer", "batiseur", "batiseurAirborne" }) do
      R.wrap(fn_name, function() return function() return R.make_name(pool) end end)
    end
  end
  if names.french then
    local pool = names.french
    R.wrap("frenchNamer", function() return function() return R.make_name(pool) end end)
  end
  -- A unit's own names, through the function the game names that unit with.
  for unit, pool in pairs(names.units or {}) do
    local fn_name = R.UNIT_NAMERS[unit]
    if fn_name and type(rawget(_G, fn_name)) == "function" then
      R.wrap(fn_name, function() return function() return R.make_name(pool) end end)
    end
  end
  if names.vehicles and #names.vehicles > 0 then
    local list = names.vehicles
    R.wrap("vehicleNamer", function() return function() return R.pick(list) end end)
  end
end

function R.variant_of(side, dude)
  return type(dude) == "table" and R.VARIANTS[side][dude.tag] or nil
end

-- The faction's [perks]: the game's changed by name, new ones as <faction id>:<key>, each icon
-- an image of the faction's. Perks are the Allied soldiers'.
function R.load_perks(f)
  if not f.perks or next(f.perks) == nil or f.replaces ~= "allied" then return end
  local P = _G.QM and _G.QM.Perks
  if not P then R.log("this QuarterMaster has no QM.Perks; the faction's perks are left out") return end
  for key, p in pairs(f.perks) do
    local keys = { name = p.name, text = p.text, buff = p.buff, weight = p.weight,
      classes = p.classes, remove = p.remove }
    if p.icon then keys.icon_image = R.image(f.root, p.icon) end
    if p.game then P.change(p.game, keys) else P.define(f.id .. ":" .. key, keys) end
  end
end

-- A vehicle's or variant's overlays as QM.Vehicles takes them: each file an image of the
-- faction's.
function R.overlays(f, list)
  if not list then return nil end
  local out = {}
  for _, o in ipairs(list) do
    local c = {}
    for k, v in pairs(o) do c[k] = v end
    c.file, c.image = nil, R.image(f.root, o.file)
    if c.image then out[#out + 1] = c else R.warn("vehicle overlay " .. tostring(o.file) .. " not loaded; left out") end
  end
  return out
end

-- A vehicle's or variant's turrets as QM.Vehicles takes them: each file an image of the
-- faction's (one that won't load leaves the turret without a picture).
function R.turrets(f, list)
  if not list then return nil end
  local out = {}
  for _, t in ipairs(list) do
    local c = {}
    for k, v in pairs(t) do c[k] = v end
    c.file, c.gun = nil, R.look(f, t.gun)
    if t.file then
      c.image = R.image(f.root, t.file)
      if not c.image then R.warn("vehicle turret " .. tostring(t.id) .. ": " .. tostring(t.file) .. " not loaded; drawn without it") end
    end
    out[#out + 1] = c
  end
  return out
end

-- The faction's [[vehicle_variants]]: each part's image the faction's, its numbers through
-- QM.Vehicles; a vehicle's own weight among its variants.
function R.load_vehicle_variants(f)
  local VQ = _G.QM and _G.QM.Vehicles
  if not VQ or not VQ.variant then
    if f.vehicle_variants and #f.vehicle_variants > 0 then R.log("this QuarterMaster has no vehicle variants; they are left out") end
    return
  end
  for _, v in ipairs(f.vehicles or {}) do
    if v.weight then VQ.base(v.tag, v.weight) end
  end
  for _, vr in ipairs(f.vehicle_variants or {}) do
    local images = {}
    for part, rel in pairs(vr.parts or {}) do images[part] = R.image(f.root, rel) end
    local debris = {}
    for _, rel in ipairs(vr.debris or {}) do
      local img = R.image(f.root, rel)
      if img then debris[#debris + 1] = img end
    end
    VQ.variant(vr.of, vr.id, { weight = vr.weight, name = vr.name, images = images,
      debris = #debris > 0 and debris or nil, stats = vr.stats, scale = vr.scale, deflect = vr.deflect,
      deflect_behind = vr.deflect_behind, damage_from = vr.damage_from, call_signs = vr.call_signs, overlays = R.overlays(f, vr.overlays),
      fires = vr.fires, muzzle = vr.muzzle, turrets = R.turrets(f, vr.turrets), dismounts = vr.dismounts,
      fixed_gun = vr.fixed_gun, machine_gun = R.look(f, vr.machine_gun), main_gun = vr.main_gun })
  end
end

-- The faction's unit variants and class looks, through QM.Art: each variant's frames are
-- images of the faction's, kept as globals qmart:<faction>:<unit>:<id>_<frame> (the name a
-- soldier keeps in the save), and the units that wear its unit's art take them too.
-- Hold points and [launchers] go to QM.Art too, owned by the faction: its launchers are drawn
-- in its own soldiers' frames.
function R.load_unit_art(f)
  local has = (f.unit_art and #f.unit_art > 0) or (f.class_looks and next(f.class_looks) ~= nil)
  local held = (f.launchers and next(f.launchers) ~= nil) or (f.holds and next(f.holds) ~= nil)
  if not has and not held then return end
  local A = _G.QM and _G.QM.Art
  if not A or not A.variant then R.log("this QuarterMaster has no unit art; variants and class looks are left out") return end
  if held and A.launcher then
    for id, l in pairs(f.launchers or {}) do
      local img = R.image(f.root, l.image)
      local fired = l.fired and R.image(f.root, l.fired) or nil
      if img then A.launcher(id, { image = img, fired = fired, grip = l.grip, owner = f.id }) end
    end
    for tag, frames in pairs(f.holds or {}) do A.hold(tag, frames, f.id) end
  elseif held then
    R.log("this QuarterMaster draws no held launchers; [launchers] and hold points are left out")
  end
  for _, ua in ipairs(f.unit_art or {}) do
    for _, v in ipairs(ua.variants or {}) do
      local images = {}
      for frame, rel in pairs(v.frames or {}) do
        local img = R.image(f.root, rel)
        if img then images[frame] = img end
      end
      local art = "qmart:" .. f.id .. ":" .. ua.unit .. ":" .. v.id
      local first = (ua.tags or {})[1]
      for _, tag in ipairs(ua.tags or {}) do
        -- An image has one size. Where this unit's own frame has another box than the unit's the
        -- frame was made for, it wears a second image, drawn as large as the first (R.worn_rule).
        local name, own, sizes = art, images, {}
        if tag ~= first and A.unit_frame then
          for frame, img in pairs(images) do
            local made = A.unit_frame({ first }, "_" .. frame)
            local ok, w, h = pcall(function() return made:getWidth(), made:getHeight() end)
            local rule = ok and R.worn_rule({ w, h }, A.unit_frame({ tag }, "_" .. frame))
            local again = rule and R.image(f.root, v.frames[frame])
            if again then
              if name == art then
                name, own = art .. ":" .. tag, {}
                for k, x in pairs(images) do own[k] = x end
              end
              own[frame], sizes[name .. "_" .. frame] = again, rule
            end
          end
        end
        if next(sizes) and type(_G.__qm_sprite_rules) == "function" then
          _G.__qm_sprite_rules("faction:" .. f.id, sizes, f.mod_id)
        end
        A.variant(tag, v.id, { art = name, weight = v.weight, where = v["where"], images = own,
          hold = v.hold, owner = f.id })
      end
    end
    if ua.weight then
      for _, tag in ipairs(ua.tags or {}) do A.base(tag, ua.weight) end
    end
  end
  local side = f.replaces == "axis" and "axis" or "allied"
  local own_size = {}
  for _, class in ipairs(f.class_look_own_size or {}) do own_size[class] = true end
  for class, frames in pairs(f.class_looks or {}) do
    local images = {}
    for frame, rel in pairs(frames) do
      local img = R.image(f.root, rel)
      if img then images[frame] = img end
    end
    A.class_look(class, { art = "qmlook:" .. f.id .. ":" .. class, side = side, images = images,
      tags = (f.class_look_units or {})[class], hold = (f.class_look_holds or {})[class], owner = f.id,
      own_size = own_size[class] })
  end
end

-- The faction's [abilities]: the game's changed by name, new ones as <faction id>:<key>, each
-- icon an image of the faction's. Abilities are the player's, the Allied side's.
-- A place list's image files as the faction's images (QM.Map keeps each under its file's name).
function R.place_images(f, list)
  if type(list) ~= "table" then return list end
  local out = {}
  for i, pl in ipairs(list) do
    local e = {}
    for k, v in pairs(pl) do e[k] = v end
    for _, k in ipairs({ "image", "destroyed" }) do
      if type(pl[k]) == "string" then
        e[k] = R.image(f.root, pl[k])
        e[k .. "_key"] = f.id .. ":" .. pl[k]
      end
    end
    out[i] = e
  end
  return out
end

function R.load_abilities(f)
  if not f.abilities or next(f.abilities) == nil or f.replaces ~= "allied" then return end
  local A = _G.QM and _G.QM.Abilities
  if not A then R.log("this QuarterMaster has no QM.Abilities; the faction's abilities are left out") return end
  for key, a in pairs(f.abilities) do
    local keys = {}
    for k, v in pairs(a) do if k ~= "game" and k ~= "icon" then keys[k] = v end end
    if a.icon then keys.icon_image = R.image(f.root, a.icon) end
    if a.place then keys.place = R.place_images(f, a.place) end
    if a.game then A.change(a.game, keys) else A.define(f.id .. ":" .. key, keys) end
  end
end

-- The faction's [conditions]: the game's changed by name, new ones as <faction id>:<key>, each
-- image the faction's. Battle conditions are the Campaign's, the Allied player's.
function R.load_conditions(f)
  if not f.conditions or next(f.conditions) == nil or f.replaces ~= "allied" then return end
  local C = _G.QM and _G.QM.Conditions
  if not C then R.log("this QuarterMaster has no QM.Conditions; the faction's conditions are left out") return end
  local order = {}
  for key in pairs(f.conditions) do order[#order + 1] = key end
  table.sort(order)
  for _, key in ipairs(order) do
    local c = f.conditions[key]
    local keys = {}
    for k, v in pairs(c) do if k ~= "game" and k ~= "icon" and k ~= "sprites" then keys[k] = v end end
    if c.icon then keys.icon_image = R.image(f.root, c.icon) end
    if c.place then keys.place = R.place_images(f, c.place) end
    if type(c.objective) == "table" and type(c.objective.target) == "table" and c.objective.target[1] == nil then
      local o = {}
      for k, v in pairs(c.objective) do o[k] = v end
      o.target = R.place_images(f, { c.objective.target })[1]
      keys.objective = o
    end
    if type(c.sprites) == "table" then
      keys.sprites = {}
      for name, s in pairs(c.sprites) do
        local img = R.image(f.root, s.file)
        if img then
          local t = { image = img }
          for a, b in pairs(s) do if a ~= "file" then t[a] = b end end
          keys.sprites[name] = t
        end
      end
    end
    if c.game then C.change(c.game, keys) else C.define(f.id .. ":" .. key, keys) end
  end
end

-- The faction's [campaign]: its maps ahead of the mods', each image the faction's. The Campaign
-- is the Allied player's.
function R.load_campaign(f)
  if type(f.campaign) ~= "table" or f.replaces ~= "allied" then return end
  local M = _G.QM and _G.QM.Campaign
  if not M then R.log("this QuarterMaster has no QM.Campaign; the faction's maps are left out") return end
  M.add(f.id, f.campaign, true, function(file) return R.image(f.root, file) end)
end

-- The faction's [[civilians]]: each look's frames loaded from the faction's files, its groups
-- ahead of the mods'.
function R.load_civilians(f)
  if type(f.civilians) ~= "table" or #f.civilians == 0 then return end
  local M = _G.QM and _G.QM.Civilians
  if not M then R.log("this QuarterMaster has no QM.Civilians; the faction's civilians are left out") return end
  local list = {}
  for _, g in ipairs(f.civilians) do
    local c = {}
    for k, v in pairs(g) do c[k] = v end
    c.looks = {}
    for _, l in ipairs(g.looks or {}) do
      local frames = {}
      for name, rel in pairs(l.files or {}) do
        if type(rel) == "table" then rel = rel[1] end
        local img = type(rel) == "string" and R.image(f.root, rel)
        if img then frames[name] = img end
      end
      c.looks[#c.looks + 1] = { id = l.id, weight = l.weight, frames = frames }
    end
    list[#list + 1] = c
  end
  M.add(f.id, list, true)
end

-- The faction's [[waves]]: its entries ahead of the mods'. Waves are the enemy's, the Axis side's.
function R.load_waves(f)
  if type(f.waves) ~= "table" or #f.waves == 0 or f.replaces ~= "axis" then return end
  local M = _G.QM and _G.QM.Waves
  if not M then R.log("this QuarterMaster has no QM.Waves; the faction's waves are left out") return end
  M.add(f.id, f.waves, true)
end

-- on_vehicle_created(vehicle, tag, side): every vehicle of a side any faction holds, for every
-- faction's hooks, once its numbers are set.
function R.wrap_vehicles()
  local wants = false
  for _, h in ipairs(R.hooks) do
    if type(h.on_vehicle_created) == "function" then wants = true end
  end
  local E = _G.QM and _G.QM.Events
  if not wants or not E or type(E.on) ~= "function" then return end
  E.on("vehicle_spawned", function(v)
    if type(v) == "table" and R.factions[v.faction] then
      R.call_hooks("on_vehicle_created", v, v.tag, v.faction)
    end
  end, "qm:faction")
end

-- on_soldier_created(soldier, unit, side): every new soldier of a side any faction holds, once
-- the game has finished making him, so his unit and numbers are his own.
function R.wrap_soldiers()
  local wants = false
  for _, h in ipairs(R.hooks) do
    if type(h.on_soldier_created) == "function" then wants = true end
  end
  local E = _G.QM and _G.QM.Events
  if not wants or not E or type(E.on) ~= "function" then return end
  E.on("soldier_spawned", function(dude)
    local side = dude.faction
    if R.factions[side] and R.VARIANTS[side] then
      R.call_hooks("on_soldier_created", dude, dude.qmUnit or R.variant_of(side, dude) or "base", side)
    end
  end, "qm:faction")
end

---------------------------------------------------------------------------------------------
-- The save: class unlocks and what is needed to undo the faction later
---------------------------------------------------------------------------------------------

function R.apply_profile(p)
  if type(p) ~= "table" then return end
  p.qmFaction = type(p.qmFaction) == "table" and p.qmFaction or {}
  p.qmFactionVanilla = type(p.qmFactionVanilla) == "table" and p.qmFactionVanilla or {}
  p.qmFactionWeaponBases = type(p.qmFactionWeaponBases) == "table" and p.qmFactionWeaponBases or {}
  for tag, def in pairs(R.weapons) do
    if def.mode == "new" then p.qmFactionWeaponBases[tag] = def.based_on end
  end
  for side, f in pairs(R.factions) do
    local id = f.side_id or f.id
    if p.qmFaction[side] ~= id or type(p.qmFactionVanilla[side]) ~= "table" then
      p.qmFactionVanilla[side] = { unlock = R.copy(p.unlock) }
      p.qmFaction[side] = id
    end
  end
  local allied = R.factions.allied
  if allied and type(p.unlock) == "table" then
    local backup = p.qmFactionVanilla.allied and p.qmFactionVanilla.allied.unlock
    if type(backup) == "table" then
      for spec, list in pairs(backup) do p.unlock[spec] = R.copy(list) end
    end
    for spec, cls in pairs(R.classes) do
      if cls.unlocks then p.unlock[spec] = R.copy(cls.unlocks) end
    end
  end
end

-- A save's weapons brought up to date with the factions: a weapon whose tag its side's
-- spawn_swap maps becomes the swap's, and a weapon a faction defines takes the definition's
-- numbers. Rebuilt by weaponCreator, as a new one is. Weapons are found as the save check
-- finds them; a weapon's side is that of the table it is held in (a soldier's faction).
function R.update_save(p)
  if type(p) ~= "table" or type(rawget(_G, "weaponCreator")) ~= "function" then return end
  local function stale(w, def)
    for _, k in ipairs(R.STAT_KEYS) do
      if k ~= "ammo" and def.stats[k] ~= nil and w[k] ~= def.stats[k] then return true end
    end
    return (def.sound ~= nil and w.sound ~= def.sound) or (def.mag ~= nil and w.magSprite ~= def.mag)
  end
  local seen = {}
  local function walk(t, side, depth)
    if depth > 12 or seen[t] then return end
    seen[t] = true
    if type(t.faction) == "string" then side = t.faction end
    if type(t.tag) == "string" and t.maxAmmo ~= nil and t.magSprite ~= nil then
      local to = nil
      for s, map in pairs(R.swaps) do
        if map[t.tag] and (side == nil or side == s) then to = map[t.tag] end
      end
      local def = R.weapons[to or t.tag]
      if to or (def and stale(t, def)) then _G.weaponCreator(t, to or t.tag) end
    end
    for _, v in pairs(t) do
      if type(v) == "table" then walk(v, side, depth + 1) end
    end
  end
  walk(p, nil, 0)
end

function R.wrap_new_profile()
  if type(rawget(_G, "newProfile")) ~= "function" then return end
  R.wrap("newProfile", function(orig) return function(...)
    local result = orig(...)
    R.try("profile reset", R.apply_profile, player)
    return result
  end end)
end

---------------------------------------------------------------------------------------------
-- Entry point
---------------------------------------------------------------------------------------------

-- [[explosions]] and [[ordnance]]: registered with QM.Explosions and QM.Ordnance. A grenade's
-- image becomes the global qmf_<faction>_<grenade>, the name its particle is drawn by.
-- An ordnance entry's replaces (game ordnance name -> "allied", "axis" or "both", as checked),
-- less any side another mod's faction holds: that faction's own choice wins there.
function R.replace_sides(f, id, replaces)
  if type(replaces) ~= "table" then return nil end
  local out = {}
  for name, word in pairs(replaces) do
    out[name] = R.swap_sides(f, id, name, word)
  end
  return next(out) and out or nil
end

-- One side word, less any side another mod's faction holds.
function R.swap_sides(f, id, key, word)
  if word ~= "allied" and word ~= "axis" and word ~= "both" then return nil end
  local sides = word == "both" and { "allied", "axis" } or { word }
  local keep = {}
  for _, side in ipairs(sides) do
    local holder = R.factions[side]
    if holder == nil or holder.mod_id == f.mod_id then
      keep[#keep + 1] = side
    else
      R.log("ordnance " .. id .. ": replacing " .. key .. " leaves the " .. (side == "allied" and "Allies" or "Germans") .. " to " .. tostring(holder.name) .. ", which holds that side")
    end
  end
  if #keep == 2 then return "both" end
  return keep[1]
end

function R.load_ordnance(f)
  local X, G = _G.QM and _G.QM.Explosions, _G.QM and _G.QM.Ordnance
  if not (X and G) then
    if (f.explosions and #f.explosions > 0) or (f.ordnance and #f.ordnance > 0) then
      R.log("this QuarterMaster has no QM.Ordnance; the faction's ordnance is left out")
    end
    return
  end
  for _, e in ipairs(f.explosions or {}) do X.load(e) end
  for _, g in ipairs(f.ordnance or {}) do
    G.register(G.compiledDef(g, f.root, R.image, R.replace_sides(f, g.id, g.replaces), "faction"))
  end
end

-- The faction's [[skills]]: QM.Skills.set for each, with its icon as its own global.
function R.load_skills(f)
  local S = _G.QM and _G.QM.Skills
  if not S then
    if f.skills and #f.skills > 0 then R.log("this QuarterMaster has no QM.Skills; the faction's skills are left out") end
    return
  end
  for _, s in ipairs(f.skills or {}) do
    local icon = nil
    if s.icon then
      local img = R.image(f.root, s.icon)
      if img then
        icon = "qmf_" .. tostring(f.id):gsub("[^%w_]", "_") .. "_skill_" .. s.class .. "_" .. s.slot
        _G[icon] = img
      end
    end
    S.set({
      class = s.class,
      slot = s.slot,
      name = s.name,
      description = s.description,
      icon = icon,
      icon_file = icon and true or nil,
      backdrop = s.backdrop or nil,
      sprite_icon = s.sprite_icon or nil,
      cooldown = s.cooldown,
      unlock = s.unlock,
      game = s.game_slot and (s.game_class .. ":" .. s.game_slot) or nil,
      ordnance = s.ordnance,
      remove = s.remove or nil,
      buff = s.buff,
      buff_radius = s.buff_radius,
      buff_targets = s.buff_targets,
      cost = s.cost,
    })
  end
end

function R.summary(f)
  local parts = {}
  local frames = 0
  for _, list in pairs(f.frames or {}) do for _ in pairs(list) do frames = frames + 1 end end
  local classes = 0
  for _ in pairs(f.classes or {}) do classes = classes + 1 end
  if frames > 0 then parts[#parts + 1] = frames .. " frames" end
  local variants, looks = 0, 0
  for _, ua in ipairs(f.unit_art or {}) do variants = variants + #(ua.variants or {}) end
  for _ in pairs(f.class_looks or {}) do looks = looks + 1 end
  if variants > 0 then parts[#parts + 1] = variants .. " unit variants" end
  if looks > 0 then parts[#parts + 1] = looks .. " class looks" end
  local launchers = 0
  for _ in pairs(f.launchers or {}) do launchers = launchers + 1 end
  if launchers > 0 then parts[#parts + 1] = launchers .. " held launchers" end
  if f.weapons and #f.weapons > 0 then parts[#parts + 1] = #f.weapons .. " weapons" end
  if classes > 0 then parts[#parts + 1] = classes .. " classes" end
  if f.vehicles and #f.vehicles > 0 then parts[#parts + 1] = #f.vehicles .. " vehicles" end
  if f.ordnance and #f.ordnance > 0 then parts[#parts + 1] = #f.ordnance .. " ordnance" end
  if f.skills and #f.skills > 0 then parts[#parts + 1] = #f.skills .. " skills" end
  if f.ranks then
    if f.ranks.promotion_skill and #f.ranks.promotion_skill > 0 then parts[#parts + 1] = "promotion skill" end
    if (f.ranks.soldier and #f.ranks.soldier > 0) or (f.ranks.officer and #f.ranks.officer > 0)
      or f.ranks.recruit or f.ranks.cadet or f.ranks.sarge then
      parts[#parts + 1] = "rank names"
    end
  end
  if f.intro then parts[#parts + 1] = "intro" end
  if #parts == 0 then
    local shared = (f.text and next(f.text)) or (f.sprites and next(f.sprites)) or (f.sounds and next(f.sounds))
    parts[1] = shared and "text and sounds only" or "nothing of its own on this side"
  end
  return table.concat(parts, ", ")
end

function R.apply(data)
  if type(data) ~= "table" or type(data.factions) ~= "table" then return end
  -- Wrapping twice would chain the wrappers and run every hook twice.
  if R.applied then
    R.log("factions already applied; ignoring a second apply")
    return
  end
  R.applied = true
  for _, f in ipairs(data.factions) do
    R.factions[f.replaces] = f
  end
  -- Allied first, then Axis, always: where both set the same name (a weapon tag), the Axis
  -- faction's is kept, as the launcher's checks say.
  for _, side in ipairs({ "allied", "axis" }) do
    local f = R.factions[side]
    if f then
      R.current = f
      local label = f.name .. " (" .. (f.side_id or f.id) .. ")"
      R.try(label .. " unit art", R.load_frames, f)
      R.try(label .. " unit variants and class looks", R.load_unit_art, f)
      R.try(label .. " sprites and sounds", R.load_sprites_and_sounds, f)
      R.try(label .. " text", R.apply_text, f)
      R.try(label .. " strings", R.apply_strings, f)
      R.try(label .. " resources", R.load_resources, f)
      R.try(label .. " bodies", R.load_bodies, f)
      R.try(label .. " soldiers", R.load_soldiers, f)
      R.try(label .. " buffs", R.load_buffs, f)
      R.try(label .. " weapons", R.load_weapons, f)
      R.try(label .. " classes", R.load_classes, f)
      R.try(label .. " voices", R.load_voices, f)
      R.try(label .. " sound lines", R.load_sound_lines, f)
      R.try(label .. " vehicles", R.load_vehicles, f)
      R.try(label .. " vehicle variants", R.load_vehicle_variants, f)
      R.try(label .. " perks", R.load_perks, f)
      R.try(label .. " ordnance", R.load_ordnance, f)
      R.try(label .. " skills", R.load_skills, f)
      R.try(label .. " abilities", R.load_abilities, f)
      R.try(label .. " conditions", R.load_conditions, f)
      R.try(label .. " campaign", R.load_campaign, f)
      R.try(label .. " waves", R.load_waves, f)
      R.try(label .. " civilians", R.load_civilians, f)
      R.try(label .. " ranks", R.load_ranks, f)
      R.try(label .. " intro", R.load_intro, f)
      R.try(label .. " names", R.wrap_names, f)
      R.try(label .. " standard issue", R.wrap_standard_issue, f)
      R.try(label .. " hooks", R.load_hooks, f)
      R.log(f.name .. " replaces the " .. (side == "allied" and "Allies" or "Germans") .. ": " .. R.summary(f))
    end
  end
  R.current = nil
  R.try("weapons", R.wrap_weapon_creator)
  R.try("ranks", R.wrap_ranks)
  R.try("intro", R.collect_intro_lines)
  R.try("weapon pools", R.wrap_pools)
  if R.factions.allied then R.try("classes", R.wrap_spec_click) end
  R.try("soldier hooks", R.wrap_soldiers)
  R.try("vehicle hooks", R.wrap_vehicles)
  R.try("profile", R.apply_profile, player)
  R.try("save weapons", R.update_save, player)
  R.try("new profile", R.wrap_new_profile)
  -- A save read later (another mode's, or the Campaign's again) is brought up to date too.
  local E = _G.QM and _G.QM.Events
  if E and type(E.on) == "function" then
    E.on("game_loaded", function()
      R.try("profile", R.apply_profile, player)
      R.try("save weapons", R.update_save, player)
    end, "qm:faction")
  end
  if R.counts.voices then R.log(R.counts.voices .. " voice lines replaced") end

  -- Public, read-only view for other mods.
  local api = { active = {}, version = 1 }
  for side, f in pairs(R.factions) do
    api.active[side] = { id = f.side_id or f.id, file_id = f.id, name = f.name, side_name = f.side_name, replaces = f.replaces, mod_id = f.mod_id, root = f.root }
  end
  function api.get(side) return api.active[side] end
  function api.weapon(tag)
    local d = R.weapons[tag]
    return d and { tag = tag, mode = d.mode, based_on = d.based_on, faction = d.faction } or nil
  end
  function api.vehicle_name(tag) return R.vehicle_names[tag] end
  _G.QMFactions = api
  _G.__qm_vehicle_label = function(v)
    if type(v) ~= "table" then return "" end
    local VQ = _G.QM and _G.QM.Vehicles
    local variant = VQ and VQ.label and VQ.label(v)
    return variant or R.vehicle_names[v.tag] or v.tag
  end

  -- Once for each side the hooks' mod holds: a file with two halves loads its hooks once,
  -- and hears of both.
  for _, h in ipairs(R.hooks) do
    if type(h.on_enable) == "function" then
      for _, side in ipairs({ "allied", "axis" }) do
        local f = R.factions[side]
        if f and f.mod_id == h.__faction.mod_id then
          R.try(h.__faction.id .. " hooks.on_enable", h.on_enable, api.active[side])
        end
      end
    end
  end
end

_G.__qm_factions_apply = R.apply
_G.__qm_factions_runtime = R
