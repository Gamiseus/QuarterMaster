-- QuarterMaster: the where block (QM.Where) and the game mode's name (QM.Mode)
-- Where something holds: by the game mode, and in the Campaign by its step (player.gainz, one
-- per battle won; the draw for a battle happens with the step it is fought at) and the sector
-- that step is in, as the game names them (sectorTell). One check for every table that takes a
-- where block.
--   where = { modes = { "classic", "trench" }, not_modes = { "rush" },
--     steps = { from, to }, sectors = { 6, "brest_fortress" } | { [6] = "always",
--     ["3"] = 4.0 }, not_in = { 17 } }
--   QM.Where.check(where[, step]) -> nil (not here), true (here), "always", or a weight. The
--     modes hold everywhere; steps, sectors and not_in are the Campaign's, and outside it a
--     block that gives any of them does not hold (a step given counts as the Campaign's).
--   QM.Where.sector([step]) -> the sector number, and its name
--   QM.Where.campaign() -> whether the game is in a Campaign
--   QM.Mode.name() -> "campaign", or Classic's modes by the names on their buttons: "classic",
--     "rush", "trench", "hasty", "close_protection", "special_operation", "proper_planning",
--     "last_stand", "airborne_challenge", "event:<name>"; "scene" on a scene's map (QM.Scenes); a mod's
--     mode by its id, "<mod id>:<key>"; or nil
--     before any game. The mode the game is set to: in a battle, the battle's (a Classic game
--     ends back on the Campaign's profile).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Where then
    local W = {}
    _G.QM.Where = W

    -- Classic's sub-games (player.mnb2SubGame, set by the deploy buttons in urb_engine.lua).
    -- 99 is the special event; the trench event plays as 8. 10 has no button.
    local MODE = _G.QM.Mode or {}
    _G.QM.Mode = MODE
    MODE.SUBGAMES = {
      [0] = "classic", [2] = "hasty", [3] = "close_protection", [4] = "special_operation", [5] = "proper_planning",
      [6] = "last_stand", [7] = "airborne_challenge", [8] = "trench", [9] = "rush",
    }
    function MODE.name()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return nil end
      if _G.QM.Scenes and _G.QM.Scenes.on_map() then return "scene" end
      -- A mod's own mode (modes_runtime.lua).
      if type(p.qmMode) == "table" then return p.qmMode.id end
      if p.gameType == 0 then
        if type(p.mazocore) == "table" or rawget(_G, "__qm_in_mazocore") then return "mazocore" end
        return "campaign"
      end
      if p.gameType ~= 1 then return nil end
      local s = tonumber(p.mnb2SubGame) or 0
      if s == 99 then
        local e = rawget(_G, "specialEvent")
        return "event:" .. (type(e) == "string" and e:lower() or "")
      end
      return MODE.SUBGAMES[s] or ("classic_" .. s)
    end

    -- name, first step, last step (nil: the rest), in the order of sectorTell2 and zoneNbrTell
    -- (sectorTell in mnb2.lua leaves the Magdeburg corridor out).
    W.SECTORS = {
      { "omaha_beach", 1, 1 }, { "aure_valley", 2, 4 }, { "hedgerows", 5, 24 }, { "st_lo", 25, 47 },
      { "vire", 48, 61 }, { "operation_luttich", 62, 67 }, { "outskirts_of_brest", 68, 84 },
      { "brest_fortress", 85, 104 }, { "siegfried_line", 105, 107 }, { "aachen", 108, 136 },
      { "hurtgen_forest", 137, 162 }, { "rhine", 163, 184 }, { "ardenne", 185, 215 },
      { "roer", 216, 231 }, { "cologne_plain", 232, 261 }, { "munchen_gladbach", 262, 267 },
      { "heart_of_germany", 268, 299 }, { "magdeburg_corridor", 300, 319 }, { "elbe_river", 320, 332 },
      { "berlin", 333, nil },
    }
    W.BY_NAME = {}
    for n, s in ipairs(W.SECTORS) do W.BY_NAME[s[1]] = n end

    local function step_now()
      local p = rawget(_G, "player")
      return type(p) == "table" and tonumber(p.gainz) or 1
    end

    function W.campaign()
      return MODE.name() == "campaign"
    end
    --- A battle on the Campaign's machinery: the Campaign's own, or one of a mod's mode.
    function W._campaign_rules()
      local p = rawget(_G, "player")
      return W.campaign() or type(p) == "table" and type(p.qmMode) == "table"
    end

    -- A Campaign of another length ([campaign] length): its step's sector is the sector of the
    -- game's step it stands for.
    function W.sector(step)
      step = tonumber(step) or step_now()
      local C = _G.QM.Campaign
      if C and C.vanillaStep then step = C.vanillaStep(step) end
      for n, s in ipairs(W.SECTORS) do
        if step >= s[2] and (s[3] == nil or step <= s[3]) then return n, s[1] end
      end
      return 1, W.SECTORS[1][1]
    end

    local function number_of(s)
      local n = tonumber(s)
      if n then return n end
      return W.BY_NAME[tostring(s)]
    end

    -- The block in one form: sectors and not_in by number. Kept on the block.
    local function compile(w)
      if w.__qm then return w.__qm end
      local c = { sectors = nil, not_in = {} }
      if type(w.steps) == "table" then
        c.from, c.to = tonumber(w.steps[1]), tonumber(w.steps[2])
      end
      -- "event" stands for every special event.
      for _, key in ipairs({ "modes", "not_modes" }) do
        if type(w[key]) == "table" then
          c[key] = {}
          for _, m in ipairs(w[key]) do c[key][tostring(m):lower()] = true end
        end
      end
      c.campaign = w.steps ~= nil or w.sectors ~= nil or w.not_in ~= nil
      if type(w.sectors) == "table" then
        c.sectors = {}
        if #w.sectors > 0 then
          for _, s in ipairs(w.sectors) do
            local n = number_of(s)
            if n then c.sectors[n] = true end
          end
        else
          for k, v in pairs(w.sectors) do
            local n = number_of(k)
            if n then
              if v == "always" then c.sectors[n] = "always"
              elseif tonumber(v) then c.sectors[n] = tonumber(v) > 0 and tonumber(v) or nil   -- 0: never there
              else c.sectors[n] = true end
            end
          end
        end
      end
      for _, s in ipairs(type(w.not_in) == "table" and w.not_in or {}) do
        local n = number_of(s)
        if n then c.not_in[n] = true end
      end
      rawset(w, "__qm", c)
      return c
    end

    local function listed(set, mode)
      return set[mode] == true or (mode:sub(1, 6) == "event:" and set.event == true)
    end

    -- outside: what a block giving Campaign keys answers outside the Campaign (default nil);
    -- the tables whose where blocks were always skipped there pass true.
    function W.check(w, step, outside)
      if type(w) ~= "table" then return true end
      local c = compile(w)
      if c.modes or c.not_modes then
        local mode = MODE.name() or ""
        if c.modes and not listed(c.modes, mode) then return nil end
        if c.not_modes and listed(c.not_modes, mode) then return nil end
      end
      if tonumber(step) == nil and not W.campaign() then
        if c.campaign then return outside end
        return true
      end
      step = tonumber(step) or step_now()
      if c.from and step < c.from then return nil end
      if c.to and step > c.to then return nil end
      local n = W.sector(step)
      if c.not_in[n] then return nil end
      if c.sectors then return c.sectors[n] end
      return true
    end

    _G.__qm_where = W.check
  end
end
