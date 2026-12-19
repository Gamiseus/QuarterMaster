-- QuarterMaster: the where block (QM.Where)
-- Where in the Campaign something holds: by the Campaign's step (player.gainz, one per battle
-- won; the draw for a battle happens with the step it is fought at) and the sector that step is
-- in, as the game names them (sectorTell). One check for every table that takes a where block.
--   where = { steps = { from, to }, sectors = { 6, "brest_fortress" } | { [6] = "always",
--     ["3"] = 4.0 }, not_in = { 17 } }
--   QM.Where.check(where[, step]) -> nil (not here), true (here), "always", or a weight
--   QM.Where.sector([step]) -> the sector number, and its name
--   QM.Where.campaign() -> whether the game is in a Campaign (where blocks hold only there)
do
  _G.QM = _G.QM or {}
  if not _G.QM.Where then
    local W = {}
    _G.QM.Where = W

    -- name, first step, last step (nil: the rest), in the order of sectorTell.
    W.SECTORS = {
      { "omaha_beach", 1, 1 }, { "aure_valley", 2, 4 }, { "hedgerows", 5, 24 }, { "st_lo", 25, 47 },
      { "vire", 48, 61 }, { "operation_luttich", 62, 67 }, { "outskirts_of_brest", 68, 84 },
      { "brest_fortress", 85, 104 }, { "siegfried_line", 105, 107 }, { "aachen", 108, 136 },
      { "hurtgen_forest", 137, 162 }, { "rhine", 163, 184 }, { "ardenne", 185, 215 },
      { "roer", 216, 231 }, { "cologne_plain", 232, 261 }, { "munchen_gladbach", 262, 267 },
      { "heart_of_germany", 268, 329 }, { "elbe_river", 330, 332 }, { "berlin", 333, nil },
    }
    W.BY_NAME = {}
    for n, s in ipairs(W.SECTORS) do W.BY_NAME[s[1]] = n end

    local function step_now()
      local p = rawget(_G, "player")
      return type(p) == "table" and tonumber(p.gainz) or 1
    end

    function W.campaign()
      local p = rawget(_G, "player")
      return type(p) == "table" and p.gameType == 0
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
              elseif tonumber(v) then c.sectors[n] = tonumber(v)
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

    function W.check(w, step)
      if type(w) ~= "table" then return true end
      local c = compile(w)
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
