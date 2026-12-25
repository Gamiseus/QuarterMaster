-- QuarterMaster: a mod's lines on the screens after a battle (QM.Debrief, feature debrief_lines)
--   QM.Debrief.add(owner, fn) -> id   fn(result) returns a line, a list of lines, or nil
--   QM.Debrief.remove(id)             stops one
--   QM.Debrief.lines(result)          -> every handler's lines, in the order they were added
-- result is { won = true | false, how = <the battle_won or battle_lost reason, or nil>,
-- screen = "won" | "lost" | "classic" | "trench", mode = QM.Mode.name() as the battle began }.
-- The lines are asked for once as the screen opens and shown while it stays open, in the
-- game's outlined white: under the title of the Campaign's won debrief (3 at most), under the
-- tip of its lost screen (4 at most), between the stats and the rule of Classic's end screen
-- (2 at most, smaller), and on Trench mode's after-action screen, under the summary's button
-- (3 at most, in that panel's column). Three hooks in drawFiles.lua and one in trenchDebrief.lua
-- call __qm_debrief_draw.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Debrief then
    local D = { handlers = {}, MAX = { won = 3, lost = 4, classic = 2, trench = 3 }, WIDTH = 900 }
    -- Where each screen's lines go: first line's y, line step, font, and the column's x and
    -- width (centred, D.WIDTH wide, unless given). Trench mode's screen has no uiFade.
    D.PLACE = {
      won = { 86, 22, "cardFont" }, lost = { 470, 28, "tpFont" },
      classic = { 640, 17, "nonoFont" }, trench = { 448, 22, "nonoFont", 739, 500, whole = true },
    }
    _G.QM.Debrief = D
    local next_id = 0
    local how = nil            -- the last battle_won or battle_lost reason
    local mode = nil           -- QM.Mode.name() as the last battle began (Classic's end goes
                               -- back to the Campaign's profile, gameType 0, before its screen)
    local shown = nil          -- { kind, lines } of the screen now open
    local last_draw = -1

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Debrief", tostring(msg)) else print("[QM][Debrief] " .. tostring(msg)) end
    end

    -- The result's reason comes from battle_won and battle_lost. Listening to them makes
    -- QuarterMaster wrap the game's damage functions, so that waits for the first handler.
    local listening = false
    local function listen()
      if listening then return end
      local E = _G.QM.Events
      if not (E and type(E.on) == "function") then return end
      listening = true
      E.on("battle_won", function(why) how = why shown = nil end, "qm:debrief")
      E.on("battle_lost", function(why) how = why shown = nil end, "qm:debrief")
      E.on("battle_start", function()
        how, shown, D.prepared = nil, nil, nil
        mode = _G.QM.Mode and _G.QM.Mode.name() or nil
      end, "qm:debrief")
    end

    function D.add(owner, fn)
      if type(fn) ~= "function" then
        warn(tostring(owner) .. ": add takes an owner and a function")
        return nil
      end
      listen()
      next_id = next_id + 1
      D.handlers[#D.handlers + 1] = { id = next_id, owner = tostring(owner or "?"), fn = fn }
      shown = nil
      return next_id
    end

    -- As a Classic battle ends, before the game goes back to the Campaign's profile (QM.Events):
    -- the lines of its end screen, asked for while the battle's is in play.
    function D.prepare()
      if #D.handlers > 0 then D.prepared = D.lines({ won = false, how = how, screen = "classic", mode = mode }) end
    end

    function D.remove(id)
      for i, h in ipairs(D.handlers) do
        if h.id == id then
          table.remove(D.handlers, i)
          shown = nil
          return true
        end
      end
      return false
    end

    function D.lines(result)
      local out = {}
      for _, h in ipairs(D.handlers) do
        local ok, r = pcall(h.fn, result)
        if not ok then
          warn(h.owner .. ": " .. tostring(r))
        elseif type(r) == "string" or type(r) == "number" then
          if tostring(r) ~= "" then out[#out + 1] = tostring(r) end
        elseif type(r) == "table" then
          for _, line in ipairs(r) do
            if (type(line) == "string" or type(line) == "number") and tostring(line) ~= "" then
              out[#out + 1] = tostring(line)
            end
          end
        end
      end
      return out
    end

    local function now()
      local t = _G.love and love.timer and love.timer.getTime
      return t and t() or os.clock()
    end

    -- The lines of the screen now open: asked for again when a screen opens (no draw for a
    -- moment before) or the other one is drawn.
    local function current(kind)
      local t = now()
      if shown == nil or shown.kind ~= kind or t - last_draw > 0.5 then
        local won = kind == "won" or (kind == "trench" and how == "held")
        local m = mode or (_G.QM.Mode and _G.QM.Mode.name()) or nil
        local lines = {}
        if kind == "classic" and D.prepared then
          for i, line in ipairs(D.prepared) do lines[i] = line end
        else
          lines = D.lines({ won = won, how = how, screen = kind, mode = m })
        end
        local max = D.MAX[kind] or 3
        while #lines > max do table.remove(lines) end
        shown = { kind = kind, lines = lines }
      end
      last_draw = t
      return shown.lines
    end

    function _G.__qm_debrief_draw(kind)
      if #D.handlers == 0 then return end
      -- Trench mode's screen is also its menu: lines only once a battle has ended.
      if kind == "trench" and how == nil then return end
      local lines = current(kind)
      if #lines == 0 then return end
      local g = _G.love and love.graphics
      if not g then return end
      local place = D.PLACE[kind] or D.PLACE.lost
      local font = rawget(_G, place[3])
      local old = g.getFont()
      if font then g.setFont(font) end
      local a = place.whole and 1 or (tonumber(rawget(_G, "uiFade")) or 255) / 255
      local width = place[5] or D.WIDTH
      local x = place[4] or (1280 - D.WIDTH) / 2
      local y, step = place[1], place[2]
      for i, line in ipairs(lines) do
        local ly = y + (i - 1) * step
        for _, o in ipairs({ { -1, 0 }, { 1, 0 }, { 0, -1 }, { 0, 1 } }) do
          g.printf({ { 0, 0, 0, a }, line }, x + o[1], ly + o[2], width, "center")
        end
        g.printf({ { 1, 1, 1, a }, line }, x, ly, width, "center")
      end
      if old then g.setFont(old) end
    end

  end
end
