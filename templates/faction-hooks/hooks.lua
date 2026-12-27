-- Example Mod: faction code hooks. See faction.toml.

-- hooks.lua returns a table with any of these four functions.
local H = {}

function H.on_enable(faction)                    -- after the faction is applied, once per side it holds
  print(faction.name .. " is active")
end

function H.on_soldier_created(dude, unit, side)  -- each new soldier of a side any faction holds, once the
                                                  -- game has finished him; unit "base", "para", "officer" ...
  if side == "allied" then dude.speed = dude.speed + 5 end
end

function H.on_weapon_created(weapon, tag)        -- after every weapon is built
end

function H.on_vehicle_created(vehicle, tag, side) -- each vehicle of a side any faction holds (check
                                                  -- side), once its numbers are set
  if tag == "sherman" then vehicle.smoke = vehicle.smoke + 2 end
end

return H
