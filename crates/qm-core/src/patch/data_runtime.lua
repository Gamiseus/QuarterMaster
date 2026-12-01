-- QuarterMaster: tables from qm.toml (QM.Data)
-- A mod's qm.toml can hold tables the game reads while it runs: [pools], and more as
-- QuarterMaster grows. The loader hands each mod's tables to QM.Data.apply once the game has
-- loaded (just before setOptionVolume, where the asset and sprite patches run), and each table
-- goes to the part of QuarterMaster that reads it (its load(mod_id, table) function).
--   QM.Data.mods[mod_id]   the tables a mod gave, as written
do
  _G.QM = _G.QM or {}
  if not _G.QM.Data then
    local D = { mods = {}, readers = {} }
    _G.QM.Data = D

    -- Which QM table reads each qm.toml table.
    D.readers = { pools = "Pools", strings = "Strings", buffs = "Buffs", vehicles = "Vehicles", perks = "Perks",
      abilities = "Abilities", conditions = "Conditions" }

    function D.apply(mod_id, tables)
      D.mods[mod_id] = tables
      for name, t in pairs(tables or {}) do
        local api = D.readers[name] and _G.QM[D.readers[name]]
        if type(api) == "table" and type(api.load) == "function" then
          local ok, err = pcall(api.load, mod_id, t)
          if not ok then print("[QM][Data] " .. mod_id .. ": [" .. name .. "] failed: " .. tostring(err)) end
        else
          print("[QM][Data] " .. mod_id .. ": nothing in this QuarterMaster reads [" .. tostring(name) .. "]")
        end
      end
    end
  end
end
