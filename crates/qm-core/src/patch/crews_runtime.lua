-- QuarterMaster: crews who leave their vehicles (QM.Crews)
-- With "crews" (or a faction that dresses tank_crew or draws a bailout frame), every place the
-- game makes a crewman leaving his vehicle calls __qm_bail_out right after, and the soldier
-- just made is marked:
--   soldier.qmCrew = 1             a crewman (QM.Events' soldier_spawned says "crew")
--   soldier.qmUnit = "tank_crew"   an Allied tank's crew who abandon it: the game makes them
--                                  First Div riflemen (tag grunt), so QM.Art draws them with
--                                  tank_crew's frames, each one it lacks the grunt's
-- and for QM.Crews.TIME seconds he is drawn with his bailout frame, where his look, variant or
-- unit has one (QM.Art), as he climbs out. The marks are kept in the save; the moment is not.
--   QM.Crews.bail_out([vehicle])   marks the soldier made last (the game's code calls it)
--   QM.Crews.bailing(soldier)      whether he is climbing out now
--   QM.Crews.tankCrew(soldier)     whether he is an Allied tank's crew
--   event crew_bailed_out(soldier, vehicle)   each crewman who left his vehicle, on the frame
--                                  after, once the game has finished making him (his class
--                                  and flag set); vehicle the one he left
do
  _G.QM = _G.QM or {}
  if not _G.QM.Crews then
    local C = { TIME = 0.6, until_ = setmetatable({}, { __mode = "k" }) }
    _G.QM.Crews = C

    local function now()
      local t = rawget(_G, "love") and love.timer
      if t and t.getTime then return t.getTime() end
      return os.clock()
    end

    function C.bail_out(veh)
      local p = rawget(_G, "player")
      local troops = type(p) == "table" and p.deployedTroops
      local d = type(troops) == "table" and troops[#troops] or nil
      if type(d) ~= "table" or C.until_[d] then return end
      d.qmCrew = 1
      if type(veh) ~= "table" then veh = nil end
      -- abandonDecision runs for armour only; its Allied crew are made First Div riflemen.
      if veh and d.faction == "allied" and d.tag == "grunt" and (tonumber(veh.armor) or 0) >= 2 then
        d.qmUnit = "tank_crew"
      end
      C.until_[d] = now() + C.TIME
      C.pending[#C.pending + 1] = { d, veh }
    end
    _G.__qm_bail_out = C.bail_out

    -- The game sets a crewman's class and flag after the line that made him: the event waits
    -- for the next frame, as soldier_spawned does.
    C.pending = {}
    function C.flush()
      if #C.pending == 0 then return end
      local list = C.pending
      C.pending = {}
      local E = _G.QM.Events
      if not (E and E.emit) then return end
      for _, x in ipairs(list) do E.emit("crew_bailed_out", x[1], x[2]) end
    end
    local E = _G.QM.Events
    if E and type(E.tick) == "function" then
      local tick = E.tick
      E.tick = function(...)
        local r = { pcall(tick, ...) }
        pcall(C.flush)
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end
      E.on("battle_end", function() C.pending = {} end, "qm:crews")
    end

    function C.bailing(s)
      local u = C.until_[s]
      if not u then return false end
      if now() >= u then
        C.until_[s] = nil
        return false
      end
      return true
    end

    function C.tankCrew(s)
      return type(s) == "table" and s.qmUnit == "tank_crew"
    end
  end
end
