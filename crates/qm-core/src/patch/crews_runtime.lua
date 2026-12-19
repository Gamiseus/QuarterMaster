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
--   event crew_bailed_out(soldier, vehicle)   each crewman, as he leaves (vehicle nil where the
--                                  game's code has none at hand)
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
      local E = _G.QM.Events
      if E and E.emit then E.emit("crew_bailed_out", d, veh) end
    end
    _G.__qm_bail_out = C.bail_out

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
