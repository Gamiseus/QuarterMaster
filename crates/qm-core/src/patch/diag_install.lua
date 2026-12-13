-- QuarterMaster: diagnostics, the last part of the startup code. Every QM table is made by now,
-- so QM.Log.watch_api can note who calls their registering functions (diag_runtime.lua).
do
  local L = _G.QM and _G.QM.Log
  if type(L) == "table" and type(L.watch_api) == "function" then
    pcall(L.watch_api)
  end
end
