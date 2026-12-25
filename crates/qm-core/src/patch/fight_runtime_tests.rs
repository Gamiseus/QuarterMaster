//! What a shot looks like, volleys, holding fire, formations, weapons of a mod's own, and a
//! vehicle picked at its spawn, each in a Lua interpreter.

use super::runtime_tests::run;

/// The parts of the game these need: a field, its soldiers' step, and what its shots call.
const FIELD: &str = r#"
math.atan2 = math.atan2 or math.atan
function randNbr(n) return n end
function distanceCheck(a, b, c, d) return math.sqrt((a - c) ^ 2 + (b - d) ^ 2) end
function addParticle(p, typez, x, y, rot) p.typez, p.sprite, p.x, p.y, p.innerRotation, p.alpha, p.lifeSpan = typez, typez, x, y, rot, 100, 0.2 end
function convertedId(id) for i, d in ipairs(player.deployedTroops) do if d.id == id then return i end end return -1 end
player = { deployedTroops = {}, deployedVehicles = {}, particles = {}, topParticles = {}, delayedAction = {}, forest = {}, rocks = {}, groundType = {}, fire = {}, gameState = 0 }
function man(id, x, y, side, spec)
  local d = { id = id, x = x, y = y, targetx = x, targety = y, faction = side or "allied", spec = spec or "rifle", tag = side or "allied", health = 100, maxHealth = 100, dead = 0,
    pinned = 0, speed = 75, moving = 0, temporaryStop = 0, actionTimer = 0, targetPointer = 0, vehicleTarget = 0, aim = 0, state = "idle", rotation = 0, playerControlled = 0,
    weapon = { tag = "m1", class = "rifle", ammo = 8, bulk = 5, range = 300 } }
  table.insert(player.deployedTroops, d)
  return d
end
"#;

/// Everybody walks to his order as the game has him: at his speed less his gun's bulk.
const WALK: &str = r#"
for _, n in ipairs({ "vehicleUpdate", "soldierAI", "vehicleVsInfantry", "vehicleVsVehicle", "createExplosion", "mapReset", "combatDecision", "infantryVsVehicle",
  "palisadeDetect", "weaponFiring2", "soldierHit2", "soldierMissed2" }) do _G[n] = function() end end
function weaponFiring(i) shots = (shots or 0) + 1 player.deployedTroops[i].weapon.ammo = player.deployedTroops[i].weapon.ammo - 1 end
function infantryUpdate(dt)
  for _, d in ipairs(player.deployedTroops) do
    local dx, dy = d.targetx - d.x, d.targety - d.y
    local far = math.sqrt(dx * dx + dy * dy)
    d.moving = 0
    if d.health > 10 and far >= 10 and d.temporaryStop <= 0 then
      local v = math.min(far, (d.speed - d.weapon.bulk) * dt)
      d.x, d.y, d.moving, d.rotation = d.x + dx / far * v, d.y + dy / far * v, 1, math.atan2(d.y - d.targety, d.x - d.targetx) + math.pi / 2
    end
    d.temporaryStop = math.max(0, d.temporaryStop - dt)
  end
end
function pass(s) for _ = 1, s * 20 do infantryUpdate(0.05) end end
"#;

#[test]
fn formations_on_the_field() {
    run(
        &[
            "events_runtime.lua",
            "ai_runtime.lua",
            "orders_runtime.lua",
            "formations_runtime.lua",
            "waves_runtime.lua",
        ],
        &format!(
            r#"{FIELD}{WALK}
--RUNTIMES--
local A, F = QM.AI, QM.Formations
local function off(men)
  local g, most = F.of(men[1]), 0
  local lead = g.leader
  local w = math.rad(g.facing)
  for _, d in ipairs(g.men) do
    if d ~= lead then
      local p = d.qmPlan
      local x, y = lead.x + p.dx * math.cos(w) - p.dy * math.sin(w), lead.y + p.dx * math.sin(w) + p.dy * math.cos(w)
      most = math.max(most, distanceCheck(d.x, d.y, x, y))
    end
  end
  return most
end
local men = {{}}
for i = 1, 7 do men[i] = man(i, 300 + i * 7 % 40, 200 + i * 30) end
men[4].speed = 60
local lead = F.form(men, "wedge", {{ x = 1200, y = 300 }})
check(lead == men[1] and #F.of(men[5]).men == 7, "one formation")
pass(9)
check(lead.x > 500 and lead.x < 1150, "on the way: " .. lead.x)
check(off(men) < 45, "in their places on the way: " .. off(men))
check(men[1].speed == 75 and men[4].speed == 60, "each at his own speed after it")
pass(12)
check(distanceCheck(lead.x, lead.y, 1200, 300) < 15 and off(men) < 16, "there, in shape: " .. off(men))
check(lead.qmPlan == nil and men[2].qmPlan.form == 1, "the way is done, the formation stands")

-- A turn, whoever orders it.
lead.targetx, lead.targety = 1200, 660
pass(12)
check(math.abs(F.of(lead).facing - 90) < 6 and off(men) < 20, "turned: " .. F.of(lead).facing .. " " .. off(men))

-- One falls: the gap is closed. The leader falls: another takes over his way.
local slots = {{}}
men[2].health, men[2].dead = 0, 1
pass(4)
for _, d in ipairs(F.of(lead).men) do if d ~= lead then slots[d.qmPlan.slot] = true end end
check(#F.of(lead).men == 6 and slots[2] and slots[3] and not slots[7] and off(men) < 20, "closed up")
A.move(lead, 1200, 200)
pass(1)
lead.health, lead.dead = 0, 1
pass(1)
local next_ = F.of(men[3]).leader
check(next_ ~= lead and next_.qmForm and next_.qmPlan == nil, "a new leader")
pass(13)
check(distanceCheck(next_.x, next_.y, 1200, 200) < 20 and off({{ men[3] }}) < 20, "on the same way: " .. next_.y)

-- About turn: the places are dealt anew, nobody runs from one end to the other.
local line = {{}}
for i = 1, 5 do line[i] = man(20 + i, 2000, 100 + i * 60) end
F.form(line, "line", {{ x = 2000, y = 300, facing = 0, now = true }})
pass(1)
local y4 = line[4].y
F.of(line[1])
A.move(line[1], 1700, 300)
pass(1)
check(math.abs(line[4].y - y4) < 30, "no change of ends")
pass(8)
check(off(line) < 20, "and the line goes back in shape")

-- A plan of the leader's; somebody stuck far off is waited for, and then not.
local two = {{ man(41, 3000, 300), man(42, 3000, 340) }}
A.plan(two[1], {{ {{ move = {{ 3300, 300 }} }}, {{ move = {{ 3300, 500 }} }} }})
F.form(two, "file")
two[2].speed = 5
pass(6)
check(two[1].x < 3150, "he waits: " .. two[1].x)
pass(25)
check(distanceCheck(two[1].x, two[1].y, 3300, 500) < 20, "but not for ever")

-- Leaving, a battle's save, a new map.
check(F.leave(line[2]) and F.of(line[2]) == nil and line[2].qmPlan == nil, "one goes his own way")
local places = {{}}
for _, d in ipairs(line) do if d.qmPlan then places[d.id] = d.qmPlan.dx .. "," .. d.qmPlan.dy end end
pass(1)
check(#F.of(line[1]).men == 4, "without him")
mapReset()
check(F.of(line[1]) == nil and line[3].qmPlan == nil and line[1].qmForm == nil, "a new map has none")

-- A group that comes in one.
function spawnAxisTroops(x, y) man(#player.deployedTroops + 100, x, y, "axis") end
local g = QM.Waves.spawn({{ units = {{ {{ unit = "base", count = 5 }} }}, formation = "line" }}, 5000, 360)
check(#g == 5 and F.of(g[3]) and F.of(g[3]).facing == 180 and off(g) < 1, "a wave in a line, facing the other side")
done()
"#
        ),
    );
}
