//! The Lua runtimes added in 2.3.0, run in a Lua interpreter with a few game stand-ins.

use std::path::Path;
use std::process::Command;

fn lua() -> Option<&'static str> {
    ["luajit", "lua5.1", "lua"]
        .into_iter()
        .find(|exe| Command::new(exe).arg("-v").output().is_ok())
}

/// Runs `body` after loading the named runtimes (from `src/patch`); it prints "ok" when every
/// check passed.
fn run(runtimes: &[&str], body: &str) {
    let Some(lua) = lua() else {
        eprintln!("skipping: needs a Lua interpreter");
        return;
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/patch");
    let mut script = String::from(
        "local fails = 0\nfunction check(c, what) if not c then print(\"FAIL \" .. what) fails = fails + 1 end end\n",
    );
    script.push_str("function done() print(fails == 0 and \"ok\" or \"failed\") end\n");
    script.push_str(body.split("--RUNTIMES--").next().unwrap_or(""));
    for r in runtimes {
        script.push_str(&format!("dofile([[{}]])\n", dir.join(r).display()));
    }
    // The map generator stops at a time limit: its clock stands still here, so a busy machine
    // builds the same map. Scripts that time something have the real one as wall_clock.
    if runtimes.contains(&"mapgroups_runtime.lua") {
        script.push_str("wall_clock = os.clock\nos.clock = function() return 0 end\n");
    }
    script.push_str(body.split("--RUNTIMES--").nth(1).unwrap_or(body));
    // A long script goes through a file: Windows caps a command line at 32K.
    let out = if script.len() > 24_000 {
        let file = std::env::temp_dir().join(format!(
            "qm_runtime_test_{}_{:?}.lua",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&file, &script).unwrap();
        let out = Command::new(lua).arg(&file).output().unwrap();
        let _ = std::fs::remove_file(&file);
        out
    } else {
        Command::new(lua).arg("-e").arg(&script).output().unwrap()
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success() && text.trim_end().ends_with("ok"),
        "Lua runtime failed: {text}"
    );
}

#[test]
fn buffs() {
    run(
        &[
            "data_runtime.lua",
            "weapons_runtime.lua",
            "skills_runtime.lua",
            "buffs_runtime.lua",
        ],
        r#"
function randNbr(n) return n end
function floatyText() end
-- The game's buffer and buffUpdate, as far as these checks need them.
function buffer(dude, t)
  dude.buff[#dude.buff + 1] = { buffType = t, buffTimer = 10, pinResist = 100, damageResist = 20 }
end
function buffUpdate()
  for _, d in ipairs(player.deployedTroops) do
    d.penetration, d.pinResist = 0, 0
    for _, b in ipairs(d.buff) do
      d.penetration = d.penetration + (b.penetration or 0)
      d.pinResist = d.pinResist + (b.pinResist or 0)
    end
  end
end
function hasBuffByTag(tag, dude)
  for _, b in ipairs(dude.buff) do if b.buffType == tag then return true end end
  return false
end
player = { deployedTroops = {} }
--RUNTIMES--
local B = QM.Buffs
local function soldier(x, faction, spec, tag)
  local d = { x = x, y = 0, faction = faction, spec = spec, health = 100, dead = 0, buff = {}, weapon = { tag = tag or "m1" } }
  table.insert(player.deployedTroops, d)
  return d
end
local a = soldier(0, "allied", "rifle", "ptrd")

-- A buff of its own, from a game buff, with stack = false.
local d = B.define("example_mod:inspired", { like = "rally", name = "Inspired", damage_resist = 5, time = 20, stack = false })
check(d.stats.pin_resist == 100 and d.stats.damage_resist == 5 and d.time == 20 and d.label == "Inspired", "like and own numbers")
check(B.give(a, "example_mod:inspired") and B.has(a, "example_mod:inspired"), "give and has")
a.buff[1].buffTimer = 3
B.give(a, "example_mod:inspired")
check(#a.buff == 1 and a.buff[1].buffTimer == 20, "stack = false starts it over")
buffer(a, "example_mod:inspired")
check(#a.buff == 1, "the game's buffer knows it")
B.remove(a, "example_mod:inspired")
check(#a.buff == 0, "removed")
check(B.give(a, "charge") and a.buff[1].buffType == "charge", "a game buff by its name")
a.buff = {}
check(not B.define("x", { time = -1, wings = 2 }).stats.wings, "a wrong key is left out")

-- Held: a weapon's buff while it is in hand, a class's while he is of it.
B.define("example_mod:heavy_round", { penetration = 35 })
QM.Weapons.set("ptrd", { buff = "example_mod:heavy_round" })
B.define("example_mod:steady", { pin_resist = 10 })
B.class("rifle", "example_mod:steady", "allied")
buffUpdate()
check(a.penetration == 35 and a.pinResist == 10, "held buffs count")
check(a.buff[1].buffTimer == 999, "and never run out")
buffUpdate()
check(#a.buff == 2, "held once")
local charged = true
B.hold_with(function(dude, out) if charged and dude == a then out["charge"] = true end end)
buffUpdate()
check(a.pinResist == 110 and #a.buff == 3 and B.has(a, "charge"), "a game buff held by its name, with the game's numbers")
buffUpdate()
check(#a.buff == 3, "and held once")
charged = false
buffUpdate()
check(a.pinResist == 10 and #a.buff == 2, "and off when no longer wanted")
local high = true
B.hold_with(function(dude, out) if high and dude == a then out["highGround"] = true end end)
buffUpdate()
local held
for _, b in ipairs(a.buff) do if b.qmBuff == "highGround" then held = b end end
check(held and held.buffType == "High ground" and held.damageResist == 10,
  "a game buff the game takes off by name is held under a name of its own")
high = false
buffUpdate()
check(#a.buff == 2, "and off again")
a.weapon = { tag = "m1" }
buffUpdate()
check(a.penetration == 0 and #a.buff == 1, "gone with the weapon")
local g = soldier(50, "axis", "rifle", "ptrd")
buffUpdate()
check(g.penetration == 35 and g.pinResist == 0, "the class buff is the Allies' only; the weapon's anyone's")
-- One buff per class and side; one without a side is both sides'.
B.define("example_mod:grim", { pin_resist = 7 })
B.class("rifle", "example_mod:grim", "axis")
buffUpdate()
check(a.pinResist == 10 and g.pinResist == 7, "each side's own class buff: " .. a.pinResist .. " " .. g.pinResist)
B.class("rifle", nil, "axis")
buffUpdate()
check(a.pinResist == 10 and g.pinResist == 0, "one side's taken off")
B.class("rifle", "example_mod:grim")
buffUpdate()
check(a.pinResist == 7 and g.pinResist == 7, "without a side, both sides'")
B.class("rifle", "example_mod:steady", "allied")
B.class("rifle", nil, "axis")
buffUpdate()
check(a.pinResist == 10 and g.pinResist == 0, "a side's own goes before it")
-- The aim bonus of the game's hold fast goes by the buff's name: a buff like it has it too.
B.define("example_mod:dug_in", { like = "hold fast", name = "Dug in", pin_resist = 1 })
check(not hasBuffByTag("hold fast", a), "no hold fast yet")
B.give(a, "example_mod:dug_in")
check(hasBuffByTag("hold fast", a) and not hasBuffByTag("charge", a) and not hasBuffByTag("hold fast", g), "like hold fast is hold fast to the game")
B.remove(a, "example_mod:dug_in")
check(not hasBuffByTag("hold fast", a), "until it is gone")
QM.Weapons.set("svt", { buff = { penetration = 5 } })
check(B.defs["held:weapon svt"] and QM.Weapons.get("svt").buff == "held:weapon svt", "a weapon's buff in place")

-- Near: allies around him (him too), or enemies.
local b = soldier(100, "allied", "medic")
local far = soldier(900, "allied", "medic")
check(B.near(a, "example_mod:inspired", 150, "allies") == 2 and B.has(b, "example_mod:inspired") and not B.has(far, "example_mod:inspired"), "allies near")
B.define("example_mod:shaken", { pin_resist = -30 })
check(B.near(a, "example_mod:shaken", 150, "enemies") == 1 and B.has(g, "example_mod:shaken"), "enemies near")

-- A skill that gives a buff.
QM.Skills.set({ class = "medic", slot = 4, name = "Rally", buff = "example_mod:inspired", buff_radius = 120, icon = "x" })
local sk = QM.Skills.get("medic", 4)
check(sk and type(sk.use) == "function", "a skill with buff gets its use")
far.buff = {}
sk.use(far)
check(B.has(far, "example_mod:inspired"), "the skill gives it")

-- [buffs] from qm.toml.
QM.Data.apply("other_mod", { buffs = { brave = { pin_resist = 50, time = "lasting" } } })
check(B.defs["other_mod:brave"] and B.defs["brave"] and B.give(far, "brave"), "[buffs] from qm.toml, by its plain name too")
check(B.has(far, "other_mod:brave") and far.buff[#far.buff].buffTimer == 999 and far.buff[#far.buff].buffType == "brave", "lasting, shown by its name")
done()
"#,
    );
}

/// Held by and auras: a unit's and a rank's buff comes and goes with the unit and the rank; an
/// aura reaches those in range of a holder (a soldier or a vehicle), allies, squad or enemies,
/// and leaves those who walk out of it.
#[test]
fn auras() {
    run(
        &[
            "data_runtime.lua",
            "weapons_runtime.lua",
            "buffs_runtime.lua",
        ],
        r#"
function buffer() end
function buffUpdate()
  for _, d in ipairs(player.deployedTroops) do
    d.damageResist, d.pinResist = 0, 0
    for _, b in ipairs(d.buff) do
      d.damageResist = d.damageResist + (b.damageResist or 0)
      d.pinResist = d.pinResist + (b.pinResist or 0)
    end
  end
end
player = { deployedTroops = {}, deployedVehicles = {} }
--RUNTIMES--
local B = QM.Buffs
local function soldier(x, faction, spec, tag, rank, mine)
  local d = { x = x, y = 0, faction = faction, spec = spec, tag = tag, rank = rank, health = 100,
    dead = 0, buff = {}, playerControlled = mine and 1 or 0 }
  table.insert(player.deployedTroops, d)
  return d
end

-- A unit's buff, and a rank's.
B.define("ir:iotv", { time = "lasting", damage_resist = 10, held_by = { units = { "para" }, side = "allied" } })
B.define("ir:veteran", { pin_resist = 20, held_by = { ranks = { 2, 3 } } })
B.define("ir:green", { pin_resist = -10, held_by = { ranks = { "recruit" } } })
local p = soldier(0, "allied", "rifle", "para", 0, true)
local base = soldier(2000, "allied", "rifle", "allied", nil, true)
local fj = soldier(4000, "axis", "rifle", "fj", 3)
buffUpdate()
check(p.damageResist == 10 and base.damageResist == 0 and fj.damageResist == 0, "the unit's buff, its side's only")
check(fj.pinResist == 20 and base.pinResist == -10 and p.pinResist == 0, "a rank's buff, and no rank yet")
local first = p.buff[1]
buffUpdate()
check(#p.buff == 1 and p.buff[1] == first, "held once, not made again")
p.rank = 2
buffUpdate()
check(p.pinResist == 20, "promoted: the rank's buff")
p.tag = "allied"
buffUpdate()
check(p.damageResist == 0 and #p.buff == 1, "another unit: its buff is off")
check(not B.define("x:none", { pin_resist = 1, held_by = {} }).held_by, "held_by naming no one is left out")

-- An aura: a squad leader's, allies within 150, not himself.
B.define("ir:lead", { pin_resist = 15, aura = { radius = 150, self = false }, held_by = { classes = { "officer" } } })
local lt = soldier(10000, "allied", "officer", "allied", 1, true)
local near = soldier(10100, "allied", "rifle", "allied", 0, true)
local far = soldier(10400, "allied", "rifle", "allied", 0, true)
local foe = soldier(10050, "axis", "rifle", "axis", 0)
buffUpdate()
check(B.has(near, "ir:lead") and not B.has(far, "ir:lead") and not B.has(foe, "ir:lead"), "allies in range")
check(not B.has(lt, "ir:lead"), "self = false: not the holder")
near.x = 10300
buffUpdate()
check(not B.has(near, "ir:lead"), "walked out of it: off")
far.x = 10120
buffUpdate()
check(B.has(far, "ir:lead"), "walked into it: on")
lt.health = 0
buffUpdate()
check(not B.has(far, "ir:lead"), "a dead holder gives nothing")
lt.health = 100

-- Two holders: each, self = false, has it from the other.
local lt2 = soldier(10100, "allied", "officer", "allied", 1, true)
buffUpdate()
check(B.has(lt, "ir:lead") and B.has(lt2, "ir:lead") and #lt.buff == 1, "holders in each other's range")

-- Enemies, squad, and a vehicle's.
B.define("ir:fear", { pin_resist = -25, aura = { radius = 200, targets = "enemies" }, held_by = { units = { "ss" } } })
local ss = soldier(20000, "axis", "rifle", "ss", 0)
local gi = soldier(20100, "allied", "rifle", "allied", 0, true)
local ally = soldier(20050, "axis", "rifle", "axis", 0)
buffUpdate()
check(B.has(gi, "ir:fear") and not B.has(ally, "ir:fear") and B.has(ss, "ir:fear"), "enemies, and the holder holds it")
B.define("ir:radio", { skill_bonus = 5, aura = { radius = 100, targets = "squad" }, held_by = { vehicles = { "sherman" } } })
local tank = { x = 30000, y = 0, tag = "sherman", faction = "allied", dead = 0 }
player.deployedVehicles[1] = tank
local mine = soldier(30050, "allied", "rifle", "allied", 0, true)
local ai = soldier(30050, "allied", "rifle", "grunt", 0, false)
buffUpdate()
check(B.has(mine, "ir:radio") and not B.has(ai, "ir:radio"), "a vehicle's aura, the squad only")
tank.dead = 1
buffUpdate()
check(not B.has(mine, "ir:radio"), "a destroyed vehicle gives nothing")

-- QM.Buffs.near takes the same targets.
B.define("ir:smoke", { stealth = 50 })
check(B.near(mine, "ir:smoke", 100, "squad") == 1 and not B.has(ai, "ir:smoke"), "near: the squad")

-- A buff from qm.toml held by its plain name.
QM.Data.apply("other_mod", { buffs = { steady = { pin_resist = 5, held_by = { classes = { "medic" } } } } })
local doc = soldier(40000, "allied", "medic", "allied", 0, true)
buffUpdate()
local b1 = doc.buff[1]
buffUpdate()
check(#doc.buff == 1 and doc.buff[1] == b1 and doc.pinResist == 5, "qm.toml held_by, held once")
done()
"#,
    );
}

/// QuarterMaster's buff numbers: plates stop hits and fill again (a buff starting, a battle's
/// start, an item taken), morale_resist and bleed_resist take their share off, and
/// wall_pass_bonus is added to the thrower's grenades.
#[test]
fn buff_numbers() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "weapons_runtime.lua",
            "buffs_runtime.lua",
            "ordnance_runtime.lua",
        ],
        r#"
roll = 1
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot) p.typez, p.x, p.y, p.rotationz = typez, x, y, rot p.wallImmune = 0 end
frag = {}
local said = {}
function floatyText(d, t) said[#said + 1] = t end
function buffer() end
function buffUpdate() end
-- The game's morale loss, bleed check and item pickup, as far as these checks need them.
function moraleHit(dude, hit) dude.morale = dude.morale - hit end
local ribs = false
function ribNoBleed(soldier) return ribs end
local taken = {}
function applyLoot(dude, loot) taken[#taken + 1] = loot end
player = { deployedTroops = {}, particles = {} }
--RUNTIMES--
local B = QM.Buffs
local a = { x = 0, y = 0, rotation = 0, xp = 0, faction = "allied", morale = 100, health = 100, dead = 0, buff = {} }
player.deployedTroops[1] = a

check(B.plates(a) == 0 and __qm_plate_stop(a) == false, "no plates: the hit goes through")
B.define("ir:iotv", { time = "lasting", plates = 2, morale_resist = 0.25, bleed_resist = 1 })
B.define("ir:mousehole", { time = "lasting", wall_pass_bonus = 40 })
check(B.numbers and B.wrapped_numbers, "the game's functions are wrapped once a buff uses a number")
B.give(a, "ir:iotv")
local left, most = B.plates(a)
check(left == 2 and most == 2, "the buff comes with its plates: " .. left .. "/" .. most)
check(__qm_plate_stop(a) and __qm_plate_stop(a), "two hits stopped")
check(__qm_plate_stop(a) == false and B.plates(a) == 0, "the third goes through")
check(said[1] == "plate stopped it, 1 left" and said[2] == "plate stopped it, none left", "told: " .. tostring(said[1]))
applyLoot(a, "medPack")
check(taken[1] == "medPack" and B.plates(a) == 2, "an item taken fills them")
__qm_plate_stop(a)
QM.Events.emit("battle_start")
check(B.plates(a) == 2, "full at a battle's start")
B.remove(a, "ir:iotv")
check(select(2, B.plates(a)) == 0 and B.plates(a) == 0, "the buff gone: no plates")

-- Morale and bleeding.
B.give(a, "ir:iotv")
moraleHit(a, 20)
check(a.morale == 85, "a quarter off the morale loss: " .. a.morale)
moraleHit(a, -10)
check(a.morale == 95, "a gain is left alone")
check(ribNoBleed(a) == true, "bleed_resist 1: never bleeds")
B.remove(a, "ir:iotv")
check(ribNoBleed(a) == false, "without it: the game's check")
check(B.total(a, "morale_resist") == 0, "none held")

-- The wall bonus goes with the thrower's grenade.
local G = QM.Ordnance
local plain = G.register({ id = "t:plain", sprite = "frag" })
local satchel = G.register({ id = "t:satchel", sprite = "frag", wall_pass = 30 })
local p = G.launch(a, plain, 400, 0)
check(p.qmWallBonus == nil and __qm_wall_hit(p, true) == true, "no bonus: a plain grenade bounces")
B.give(a, "ir:mousehole")
p = G.launch(a, plain, 400, 0)
roll = 40
check(p.qmWallBonus == 40 and __qm_wall_hit(p, true) == false, "a plain grenade goes in at 40")
p = G.launch(a, plain, 400, 0)
roll = 41
check(__qm_wall_hit(p, true) == true, "and bounces at 41")
p = G.launch(a, satchel, 400, 0)
roll = 70
check(__qm_wall_hit(p, true) == false, "30 + 40: goes in at 70")
done()
"#,
    );
}

/// Buffs held by objects: by catalogue name, tree and map group; their auras reach soldiers,
/// counted with scale up to max; object numbers (cover, sight, blast resistance) go on and off
/// the objects; an aura with targets = "objects" reaches objects; damage each second.
#[test]
fn object_buffs() {
    run(
        &["buffs_runtime.lua"],
        r#"
function randNbr(n) return n end
function floatyText() end
function buffer(dude, t) dude.buff[#dude.buff + 1] = { buffType = t, buffTimer = 10 } end
function buffUpdate() end
deaths = {}
function death(d) d.dead = 1 deaths[#deaths + 1] = d end
function dropLoot() end
removed = {}
function removeSmokeLos(x, y)
  local best, bd = nil, 1e9
  for i, l in ipairs(player.losBlockers) do
    local dd = (l.x - x) ^ 2 + (l.y - y) ^ 2
    if dd < bd then best, bd = i, dd end
  end
  if best then removed[#removed + 1] = table.remove(player.losBlockers, best) end
end
destroyed = 0
function destruction(x, y, radius)
  for _, l in ipairs({ "placeables", "forest" }) do
    for i = #player[l], 1, -1 do
      local e = player[l][i]
      if (e.x - x) ^ 2 + (e.y - y) ^ 2 <= radius * radius then table.remove(player[l], i) destroyed = destroyed + 1 end
    end
  end
end
player = { deployedTroops = {}, deployedVehicles = {}, placeables = {}, deco = {}, buildings = {}, rocks = {},
  forest = {}, groundType = {}, losBlockers = {} }
--RUNTIMES--
local B = QM.Buffs
local function soldier(x, y, faction)
  local d = { x = x, y = y, faction = faction, spec = "rifle", health = 100, dead = 0, buff = {}, weapon = { tag = "m1" } }
  table.insert(player.deployedTroops, d)
  return d
end
local function held(d, name)
  for _, b in ipairs(d.buff) do if b.qmBuff == name then return b end end
end

-- A thicket: every bush holds it; it slows whoever is near, more among more bushes.
B.define("t:thicket", { time = "lasting", move_bonus = -10, held_by = { objects = { "t:bush" } },
  aura = { radius = 60, targets = "all", scale = 1, max = 3 } })
for i = 0, 3 do
  table.insert(player.placeables, { name = "crate1", qmId = "t:bush", x = 1000 + i * 20, y = 100 })
end
local among = soldier(1030, 100, "allied")
local edge = soldier(1110, 100, "axis")
local far = soldier(3000, 100, "allied")
B.hold_all()
check(held(among, "t:thicket") and held(among, "t:thicket").moveBonus == -30, "four bushes in reach, three counted: " .. tostring(held(among, "t:thicket") and held(among, "t:thicket").moveBonus))
check(held(edge, "t:thicket") and held(edge, "t:thicket").moveBonus == -10, "one in reach, either side (all)")
check(held(far, "t:thicket") == nil, "none in reach")
check(held(among, "t:thicket").qmTimes == 3, "its multiple kept on it")

-- Bushes cut down: the lists change, the holders are found again.
table.remove(player.placeables)
table.remove(player.placeables)
table.remove(player.placeables)
B.hold_all()
check(held(among, "t:thicket").moveBonus == -10, "one bush left")
player.placeables = {}
B.hold_all()
check(held(among, "t:thicket") == nil, "none left, none held")

-- Trees and map groups hold too; side is the object's.
B.define("t:woods", { time = "lasting", stealth = 20, held_by = { trees = { 2 }, side = "allied" },
  aura = { radius = 50, targets = "allies" } })
table.insert(player.forest, { type = 2, x = 5000, y = 300, radius = 40 })
table.insert(player.forest, { type = 5, x = 6000, y = 300, radius = 40 })
local scout = soldier(5010, 300, "allied")
local enemy = soldier(5010, 310, "axis")
local by5 = soldier(6010, 300, "allied")
B.hold_all()
check(held(scout, "t:woods") and not held(enemy, "t:woods") and not held(by5, "t:woods"), "a type 2 tree, for its side")
-- An Axis buff: objects of no side are its; one placed for the Allies is not.
B.define("t:axis_post", { time = "lasting", pin_resist = 5, held_by = { objects = { "t:post" }, side = "axis" },
  aura = { radius = 30, targets = "allies" } })
table.insert(player.deco, { name = "dirt1", qmId = "t:post", x = 7000, y = 100 })
table.insert(player.deco, { name = "dirt1", qmId = "t:post", x = 7500, y = 100, qmSide = "allied" })
local ax1, ax2 = soldier(7005, 100, "axis"), soldier(7505, 100, "axis")
B.hold_all()
check(held(ax1, "t:axis_post") and not held(ax2, "t:axis_post"), "the buff's side for an object of none")
B.define("t:orchard", { time = "lasting", pin_resist = 10, held_by = { groups = { "t:valley:orchard" } },
  aura = { radius = 40, targets = "all" } })
table.insert(player.deco, { name = "dirt1", qmMapGroup = "t:valley:orchard", x = 8000, y = 100 })
local picker = soldier(8020, 100, "axis")
B.hold_all()
check(held(picker, "t:orchard"), "a map group's member")
check(not held(scout, "t:orchard"), "far from it")
check(#B.object_holders()["t:woods"].list == 1, "the holders, gathered once")
-- An object placed with an aura of its own (QM.Map.place): its radius, targets and side.
B.define("t:rally", { time = "lasting", pin_resist = 10 })
local flag = { name = "crate1", x = 9000, y = 100, qmAura = { buff = "t:rally", radius = 200, targets = "enemies", side = "axis" } }
table.insert(player.placeables, flag)
local by, out_of, own = soldier(9150, 100, "allied"), soldier(9250, 100, "allied"), soldier(9000, 100, "axis")
B.placed_auras_used()
B.hold_all()
check(held(by, "t:rally") and not held(out_of, "t:rally") and not held(own, "t:rally"), "a placed object's aura")
flag.x = 9200
B.objects_changed()
B.hold_all()
check(held(by, "t:rally") and held(out_of, "t:rally"), "moved with it")
table.remove(player.placeables)
B.hold_all()
check(not held(by, "t:rally"), "gone with it")

-- Object numbers: cover and sight on the objects that hold them, off when they stop.
B.define("t:hardened", { time = "lasting", cover = 20, sight = 30, blast_resist = 100,
  held_by = { objects = { "sandBags" } } })
local bags = { name = "sandBags", qmObject = "sandBags", x = 400, y = 200, cheeseID = 77 }
table.insert(player.placeables, bags)
local gt = { cover = 50, cheeseID = 77, x = 380, y = 190, width = 40, length = 20 }
table.insert(player.groundType, gt)
B.hold_all()
check(gt.cover == 70 and bags.qmSightBlocker and bags.qmSightBlocker.radius == 30, "cover 50 + 20, and a sight blocker")
check(player.losBlockers[#player.losBlockers].type == "qmObject", "in the game's blockers")
B.hold_all()
local n = 0
for _, l in ipairs(player.losBlockers) do if l.type == "qmObject" then n = n + 1 end end
check(n == 1, "one blocker a second, not one more each time: " .. n)
-- A save and load: the list and the object no longer share the blocker; still one, after.
player.losBlockers = { { x = 400, y = 200, radius = 30, type = "qmObject" } }
bags.qmSightBlocker = { x = 400, y = 200, radius = 30, type = "qmObject" }
B.with_numbers = nil
B.hold_all()
n = 0
for _, l in ipairs(player.losBlockers) do if l.type == "qmObject" then n = n + 1 end end
check(n == 1 and player.losBlockers[1] == bags.qmSightBlocker, "one, the object's own, after a load")
-- A smoke grenade's cloud nearby ends: the object's blocker is not the one taken.
local smoke = { x = 600, y = 200, radius = 50, type = "smoke" }
table.insert(player.losBlockers, smoke)
removeSmokeLos(400, 200)
check(#removed == 1 and removed[1] == smoke and bags.qmSightBlocker, "the smoke's cloud goes, the object's blocker stays")
-- A blast it shrugs off (blast_resist 100), one beside it that it doesn't.
-- Beyond the radius by less than 100: still shielded (the game takes some objects there).
local far_bags = { name = "sandBags", qmObject = "sandBags", x = 560, y = 200, cheeseID = 78 }
table.insert(player.placeables, far_bags)
B.objects_dirty = true
B.hold_all()
check(far_bags.qmBlastResist == 100, "the far bags hold it too")
local crate = { name = "crate1", x = 420, y = 200 }
table.insert(player.placeables, crate)
destruction(400, 200, 100)
local standing = false
for _, e in ipairs(player.placeables) do if e == bags then standing = true end end
check(standing and destroyed == 1, "the hardened bags stand, the crate goes")
-- A vehicle's aura that reaches objects keeps to the side its buff names.
B.define("t:mender", { time = "lasting", cover = 5, held_by = { vehicles = { "halftrack" }, side = "allied" },
  aura = { radius = 50, targets = "objects" } })
local wall = { name = "wall", x = 12000, y = 200, cheeseID = 90 }
local wall_ground = { cover = 40, cheeseID = 90, x = 11990, y = 190, width = 40, length = 20 }
table.insert(player.placeables, wall)
table.insert(player.groundType, wall_ground)
player.deployedVehicles = { { tag = "halftrack", faction = "axis", x = 12000, y = 210, dead = 0 } }
B.hold_all()
check(wall_ground.cover == 40, "the other side's vehicle gives nothing: " .. wall_ground.cover)
player.deployedVehicles[1].faction = "allied"
B.hold_all()
check(wall_ground.cover == 45, "its side's does")
player.deployedVehicles = {}
-- The buff gone: its numbers come off.
B.object_held["t:hardened"] = nil
B.held["t:hardened"] = nil
B.objects_dirty = true
B.hold_all()
check(gt.cover == 50 and bags.qmSightBlocker == nil, "cover back to 50, the blocker gone")
local still = false
for _, l in ipairs(player.losBlockers) do if l.type == "qmObject" then still = true end end
check(not still, "and out of the game's list")

-- An engineer's aura reaching objects: cover on the sandbags round him while he is near.
B.define("t:engineer", { time = "lasting", cover = 15, held_by = { classes = { "engy" } },
  aura = { radius = 100, targets = "objects" } })
local engy = soldier(450, 200, "allied")
engy.spec = "engy"
B.hold_all()
local mate = soldier(460, 210, "allied")
B.hold_all()
check(gt.cover == 65, "the engineer beside them: 50 + 15 (" .. tostring(gt.cover) .. ")")
check(held(engy, "t:engineer") and not held(mate, "t:engineer"), "he holds it; the soldier beside him doesn't get it")
engy.x = 2000
B.hold_all()
check(gt.cover == 50, "gone: back to 50")

-- Fire catches a hay bale that burns, once while its fire lasts.
fires = 0
function createFire(x, y, size) fires = fires + 1 player.fire[#player.fire + 1] = { x = x, y = y, size = size / 10 } end
player.fire = { { x = 3020, y = 900, size = 0.4 } }
B.define("t:dry", { time = "lasting", burns = 100, held_by = { objects = { "hayBale" } } })
table.insert(player.deco, { name = "hayBale", qmObject = "hayBale", x = 3000, y = 900 })
table.insert(player.deco, { name = "hayBale", qmObject = "hayBale", x = 3400, y = 900 })
B.hold_all()
check(fires == 1, "the near bale catches, the far one not: " .. fires)
B.hold_all()
check(fires == 1, "not again while it burns")
table.remove(player.fire)
B.hold_all()
check(fires == 1, "its fire out, it has burnt: never again, though a fire is near")
player.fire = {}

-- Damage each second.
B.define("t:toxic", { time = "lasting", damage_per_second = 30, held_by = { objects = { "t:pool" } },
  aura = { radius = 40, targets = "all" } })
table.insert(player.deco, { name = "dirt1", qmId = "t:pool", x = 9000, y = 500 })
local wader = soldier(9010, 500, "allied")
B.hold_all()
check(wader.health == 70, "thirty a second: " .. wader.health)
B.hold_all() B.hold_all()
check(wader.dead == 1 and #deaths == 1, "and dead at ten or less")
done()
"#,
    );
}

/// Ordnance and walls: wall_immune at the throw, wall_pass (in, no bounce while inside, back
/// in on the way out), wall_pass_range by distance, and scatter by share and experience.
/// Era weapons: a hand-to-hand weapon is never fired and charges; reload_time scales the
/// reload; each shot raises soldier_fired and leaves muzzle smoke that thickens and clears; a
/// volley fires every volley weapon in reach, spread over its stagger; an impact explosion
/// hurts only the nearest soldier, solid shot every one along its line.
#[test]
fn era_weapons() {
    run(
        &[
            "events_runtime.lua",
            "ordnance_runtime.lua",
            "weapons_runtime.lua",
        ],
        r#"
local t = 0
love = { timer = { getTime = function() return t end } }
function randNbr(n) return n end
function addParticle(p, typez, x, y, rot) p.typez = typez end
function spawnBlood() end
deaths = {}
function death(d) d.dead = 1 deaths[#deaths + 1] = d end
function dropLoot() end
fired = {}
function weaponFiring(idz) fired[#fired + 1] = { idz = idz, at = t, target = player.deployedTroops[idz].targetPointer } end
player = { losBlockers = {}, particles = {}, topParticles = {}, deployedTroops = {}, explosions = {} }
--RUNTIMES--
local W, X = QM.Weapons, QM.Explosions
W.set("sword", { ranged = false, charge = true })
W.set("musket", { reload_time = 11.4, muzzle_smoke = 3, volley_stagger = 1 })
local swordsman = { weapon = { tag = "sword", ammo = 5 }, x = 0, y = 0 }
local enemy = { x = 300, y = 40 }
check(not __qm_wk_can_fire(swordsman), "a sword is never fired")
check(__qm_wk_melee_only(swordsman, enemy) and swordsman.targetx == 300 and swordsman.targety == 40, "he charges")
local axe = { weapon = { tag = "sword", ammo = 5 }, x = 0, y = 0, faction = "axis", temporaryStop = 3 }
__qm_wk_melee_only(axe, enemy)
check(axe.temporaryStop == 0, "a German swordsman isn't stopped to take aim")
local rifle = { weapon = { tag = "m1", ammo = 5 }, x = 0, y = 0 }
check(not __qm_wk_melee_only(rifle, enemy) and __qm_wk_can_fire(rifle), "a rifle fires as the game's")
-- A vehicle: he lets it go, also one he aimed at in a save from before.
local tank = { weapon = { tag = "sword", ammo = 5 }, state = "aim", aim = 1, targetPointer = 7, vehicleTarget = 1, temporaryStop = 3 }
check(__qm_wk_leaves_vehicle(tank) and tank.targetPointer == 0 and tank.vehicleTarget == 0 and tank.aim == 0
  and tank.temporaryStop == 0 and tank.state == "idle", "a sword is never aimed at a vehicle")
check(not __qm_wk_leaves_vehicle(rifle), "a rifle is")
tank.vehicleTarget, tank.targetPointer, tank.aim = 1, 7, 1
check(not __qm_wk_can_fire(tank) and tank.targetPointer == 0 and tank.aim == 0, "one already aimed at is let go")
check(math.abs(__qm_wk_reload({ weapon = { tag = "musket" } }) - 2) < 1e-9 and __qm_wk_reload(rifle) == 1, "reload_time scales the steps")

-- soldier_fired and muzzle smoke.
local shots = {}
QM.Events.on("soldier_fired", function(s, target, hit, x, y) shots[#shots + 1] = { s, target, hit, x, y } end)
local m1 = { id = 1, faction = "allied", health = 100, weapon = { tag = "musket", ammo = 1, range = 200 }, x = 0, y = 0, rotation = 0 }
__qm_wk_fired(m1, enemy, true)
check(#shots == 1 and shots[1][1] == m1 and shots[1][3] == true and shots[1][4] == 300, "soldier_fired")
check(#player.losBlockers == 1 and player.losBlockers[1].type == "qmMuzzle", "the smoke blocks sight")
t = 2
__qm_wk_fired(m1, enemy, false)
check(#player.losBlockers == 1, "a shot by smoke already there thickens it")
t = 4.9
W.frame()
check(#player.losBlockers == 1, "it hangs from the last shot")
t = 5.1
W.frame()
check(#player.losBlockers == 0, "then clears")
__qm_wk_fired(rifle, enemy, false)
check(#player.losBlockers == 0 and #shots == 3, "a gun with no muzzle_smoke leaves none")

-- A volley: two muskets, one rifle; one enemy in reach.
local m2 = { id = 2, faction = "allied", health = 100, weapon = { tag = "musket", ammo = 1, range = 200 }, x = 0, y = 50 }
local r1 = { id = 3, faction = "allied", health = 100, weapon = { tag = "m1", ammo = 5, range = 200 }, x = 0, y = 90 }
local foe = { id = 9, faction = "axis", health = 100, x = 300, y = 0 }
player.deployedTroops = { m1, m2, r1, foe }
t = 10
check(W.volley() == 2, "the two muskets")
check(#fired == 1 and fired[1].idz == 1 and fired[1].target == 9, "the first at once, at the enemy")
t = 10.5
W.frame()
check(#fired == 1, "the second waits")
t = 11
W.frame()
check(#fired == 2 and fired[2].idz == 2, "and fires at the stagger's end")
check(W.volley({ weapons = { "m1" } }) == 1, "the weapons listed")
-- The game's shot for a gunner picks from his own list: for a volley, its enemy alone.
local plain_fire, list = weaponFiring, { 77, 78 }
r1.spec, r1.targetOpportunities = "gunner", list
local picked
function weaponFiring(idz) picked = player.deployedTroops[idz].targetOpportunities end
W.volley({ weapons = { "m1" } })
check(#picked == 1 and picked[1] == 9 and r1.targetOpportunities == list, "a gunner fires at the volley's enemy")
weaponFiring, r1.spec = plain_fire, nil

-- Impact explosions.
X.register({ id = "arrow", impact = true, fragDamage = 40 })
local near = { faction = "axis", health = 100, x = 102, y = 100, damageResist = 0 }
local far = { faction = "axis", health = 100, x = 130, y = 100, damageResist = 0 }
player.deployedTroops = { near, far }
check(__qm_impact("arrow", 100, 100, nil) and near.health == 60 and far.health == 100, "only the soldier where it lands")
check(#player.explosions == 0 and not __qm_impact("mineExplosion", 0, 0), "nothing of the game's; the game's own explosions pass")
X.register({ id = "ball", impact = true, solid_shot = true, fragDamage = 95, fragRadius = 10 })
local gun = { x = 0, y = 100 }
local a1 = { health = 100, x = 50, y = 104, damageResist = 0 }
local a2 = { health = 100, x = 80, y = 97, damageResist = 0 }
local off = { health = 100, x = 60, y = 140, damageResist = 0 }
player.deployedTroops = { gun, a1, a2, off }
__qm_impact("ball", 120, 100, gun)
check(a1.health == 5 and a2.health == 5 and off.health == 100 and gun.health == nil, "solid shot down its line")
check(#deaths == 2, "the dead die")

-- qm.toml's, as the loader compiles them.
QM.Ordnance.load("m", { explosions = { { id = "m:shot", based_on = "frag", impact = true, solid_shot = true, numbers = { fragDamage = 60, fragRadius = 10 } } } })
a1.health, a2.health = 100, 100
check(__qm_impact("m:shot", 120, 100, gun) and a1.health == 40 and a2.health == 40, "[[explosions]] with impact and solid_shot")

-- Line of sight, as the game's fragments ask: a wall at x 40 stands between.
function los(x1, x2, y1, y2) return not ((x1 < 40 and x2 > 40) or (x1 > 40 and x2 < 40)) end
local b1 = { health = 100, x = 35, y = 100, damageResist = 0 }
local b2 = { health = 100, x = 60, y = 100, damageResist = 0 }
local mate = { health = 100, x = 20, y = 100, damageResist = 0 }
player.deployedTroops = { gun, b1, b2, mate }
__qm_impact("ball", 120, 100, gun)
check(b1.health == 5 and b2.health == 100, "solid shot stops at the wall: " .. b2.health)
check(mate.health == 100, "the men beside the gun are not on its line")
local hidden = { faction = "axis", health = 100, x = 45, y = 100, damageResist = 0 }
player.deployedTroops = { hidden }
__qm_impact("arrow", 38, 100, nil)
check(hidden.health == 100, "an arrow landing behind a wall hurts nobody on the other side")
hidden.onRock = 1
__qm_impact("arrow", 38, 100, nil)
check(hidden.health == 60, "one on a rock is always in reach")
los = nil

-- The game ends a smoke grenade's cloud by the blocker nearest its spot: never the muzzle's.
player.losBlockers = {}
function removeSmokeLos(x, y)
  local best, bd = nil, 1e9
  for i, l in ipairs(player.losBlockers) do
    local dd = (l.x - x) ^ 2 + (l.y - y) ^ 2
    if dd < bd then best, bd = i, dd end
  end
  if best then table.remove(player.losBlockers, best) end
end
local grenade = { x = 200, y = 200, radius = 50, type = "smoke" }
table.insert(player.losBlockers, grenade)
t = 20
__qm_wk_fired({ weapon = { tag = "musket" }, x = 190, y = 190, rotation = 0 }, enemy, true)
check(#player.losBlockers == 2, "the musket's smoke beside the grenade's")
_G["removeSmokeLos"](190, 214)
check(#player.losBlockers == 1 and player.losBlockers[1].type == "qmMuzzle", "the grenade's cloud goes, the musket's stays")

-- A battle loaded from a save: the smoke's blockers came with it, what clears them did not.
W.muzzle = {}
table.insert(player.losBlockers, { x = 1, y = 1, radius = 50, type = "smoke" })
QM.Events.emit("game_loaded", "save")
check(#player.losBlockers == 1 and player.losBlockers[1].type == "smoke", "muzzle smoke from a save is gone, a grenade's stays")

-- A volley fires only at an enemy the soldier can see.
function los2(a, e) return e.id ~= 9 end
local seen_foe = { id = 8, faction = "axis", health = 100, x = 500, y = 0 }
local m3 = { id = 4, faction = "allied", health = 100, weapon = { tag = "musket", ammo = 1, range = 200 }, x = 0, y = 0, rotation = 0 }
player.deployedTroops = { m3, foe, seen_foe }
fired = {}
check(W.volley() == 1 and fired[1].target == 8, "the nearest enemy he can see")
los2 = nil
done()
"#,
    );
}

/// A launcher's round: armed as the game's bazooka, fired with the game's shot but without its
/// rocket, flying flat with its own sprite; it strays as the game's rocket does unless it has
/// its own scatter; out of range, nothing is fired.
#[test]
fn ordnance_launcher() {
    run(
        &["ordnance_runtime.lua"],
        r#"
roll = 1
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot) p.typez, p.x, p.y, p.rotationz = typez, x, y, rot end
function convertedId(id) return id end
specID = 1
player = { particles = {}, deployedTroops = {}, delayedAction = {}, screenx = 0, screeny = 0, textCue = {} }
at4img = { getWidth = function() return 10 end, getHeight = function() return 30 end }
zooked = 0
function zooking(dude, x, y)
  zooked = zooked + 1
  local a = player.delayedAction
  a[#a + 1] = { action = "bazookaBlasting" }
  a[#a + 1] = { action = "bazookaHit", arg1 = x, arg2 = y }
  dude.state, dude.aim, dude.skill1Timer = "bazookaFired", 0, 120
end
--RUNTIMES--
local G = QM.Ordnance
local at4 = G.register({ id = "t:at4", kind = "launcher", sprite = "at4img" })
check(at4.kind == "launcher" and at4.explosion == "faustExplosion" and at4.cooldown == 300 and at4.range == 1000, "the bazooka's defaults")
check(G.flat(at4) and not G.flat(G.register({ id = "t:frag", sprite = "at4img" })), "flies flat")
local carl = G.register({ id = "t:carl", kind = "launcher", sprite = "at4img", scatter = 0, range = 800, cooldown = 20, speed = 700 })
check(carl.speed == 700, "speed kept")

local dude = { x = 0, y = 0, rotation = 0, xp = 0, health = 100, death = 0, skill1Timer = 0, skill3Timer = 0 }
player.deployedTroops[1] = dude
G.arm(dude, at4, 3)
check(mousePrompt == at4.prompt and dude.state == "bazooka" and dude.aim == 1, "armed: shouldered")
check(G.click(300, 0) == true, "the click is taken")
check(zooked == 1, "the game's shot")
local hits, blasting = 0, 0
for _, a in ipairs(player.delayedAction) do
  if a.action == "bazookaHit" then hits = hits + 1 elseif a.action == "bazookaBlasting" then blasting = blasting + 1 end
end
check(hits == 0 and blasting == 1, "without the game's rocket")
local p = player.particles[#player.particles]
check(p and p.typez == "rifleGrenade" and p.sprite == "at4img" and p.qmOrdnance == "t:at4" and p.qmBy == dude, "its round, flat")
-- 300 away strays up to 30 each way, as the game's rocket: roll 1 is 28 over on each axis.
check(p.targetx == 328 and p.targety == 28, "strays: " .. p.targetx .. "," .. p.targety)
check(dude.skill3Timer == 300 and dude.skill1Timer == 0, "its slot's cooldown; the bazooka's left alone")

-- Its own scatter (0: on the mark) and range.
dude.skill3Timer, specID = 0, 1          -- the click deselects him (specID -99): select him again
G.arm(dude, carl, 3)
G.click(500, 40)
p = player.particles[#player.particles]
check(p.qmOrdnance == "t:carl" and p.targetx == 500 and p.targety == 40 and p.velocity == 700 and dude.skill3Timer == 20, "on the mark")
local n = #player.particles
dude.skill3Timer, specID = 0, 1          -- the click deselects him (specID -99): select him again
G.arm(dude, carl, 3)
G.click(900, 0)
check(#player.particles == n and zooked == 2 and dude.state == "idle" and #player.textCue == 1, "too far: not fired")
done()
"#,
    );
}

#[test]
fn ordnance_walls_and_scatter() {
    run(
        &["ordnance_runtime.lua"],
        r#"
roll = 1
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot) p.typez, p.x, p.y, p.rotationz = typez, x, y, rot p.wallImmune = 0 end
player = { particles = {}, deployedTroops = {} }
frag = {}
--RUNTIMES--
local G = QM.Ordnance
local satchel = G.register({ id = "t:satchel", sprite = "frag", wall_immune = 0.5, wall_pass = 60,
  wall_pass_range = { 100, 300 }, scatter = { 0.2, 0.0 } })
local plain = G.register({ id = "t:plain", sprite = "frag" })
check(satchel.wall_pass == 60 and satchel.wall_immune == 0.5, "keys kept")
local mortar = G.register({ id = "t:mortar", kind = "mortar", wall_pass = 50, scatter = 0.1 })
check(mortar.wall_pass == nil and mortar.scatter == nil, "not for a mortar")

local dude = { x = 0, y = 0, rotation = 0, xp = 0 }
-- Scatter: 0.2 of a 400 throw is up to 80 off on each axis; roll 1 lands 79 short of each.
local p = G.launch(dude, satchel, 400, 0)
check(p.targetx == 400 + 1 - 80 and p.targety == 1 - 80, "scatter: " .. p.targetx .. "," .. p.targety)
check(p.wallImmune == 0.5 and p.qmFromX == 0, "wall_immune and where it came from")
dude.xp = 100
p = G.launch(dude, satchel, 400, 0)
check(p.targetx == 400 and p.targety == 0, "a veteran's scatter of 0 lands on the mark")
local q = G.launch(dude, plain, 400, 0)
check(q.targetx == 400 and (q.wallImmune or 0) == 0, "no keys: as the game")

-- Walls: a plain grenade bounces when inside; a satchel goes in at 60% when near.
check(__qm_wall_hit(q, true) == true and __qm_wall_hit(q, false) == false, "plain: the game's check")
p.x, p.y = 50, 0
roll = 60
check(__qm_wall_hit(p, true) == false and p.qmInside, "goes in (roll 60 of 60)")
check(__qm_wall_hit(p, true) == false, "no bounce while inside")
check(__qm_wall_hit(p, false) == true and not p.qmInside, "bounces back in on the way out")
local r = G.launch(dude, satchel, 400, 0)
r.x, r.y = 200, 0
roll = 31
check(__qm_wall_hit(r, true) == true, "at 200, half the chance: 30, roll 31 bounces")
r.x = 350
roll = 1
check(__qm_wall_hit(r, true) == true, "past far: never")
check(__qm_wall_hit({ typez = "smoke" }, false) == false, "other particles: the game's")

-- The blast knows who threw it (the game's glancing blows ask whether he was behind).
local blasts = {}
function createExplosion(tag, x, y, dad) blasts[#blasts + 1] = { tag = tag, dad = dad } end
local boom = G.register({ id = "t:boom", sprite = "frag", explosion = "fragExplosion" })
local thrown = G.launch(dude, boom, 300, 0)
check(G.blast(thrown, 300, 0) and blasts[#blasts].dad == dude, "a thrown blast's dad is the thrower")
local flat = G.register({ id = "t:flat", kind = "rifle", sprite = "frag", explosion = "fragExplosion" })
local shot = G.launchFlat(dude, flat, 300, 0)
check(G.blast(shot, 300, 0) and blasts[#blasts].dad == dude, "a flat shot's too")

-- Slugger throws 1.15 times as far, and the grenade gets there.
function hasPerk(d, n) return d.slugger and n == 1 end
local slugger = { x = 0, y = 0, rotation = 0, xp = 0, perks = {}, slugger = true }
check(G.launch(slugger, plain, 1100, 0).targetx == 1100, "Slugger: past the plain range")
check(math.abs(G.launch(slugger, plain, 2000, 0).targetx - 1150) < 1e-6, "and no farther than his own")
check(G.launch(dude, plain, 1100, 0).targetx == 1000, "without the perk, the plain range")
hasPerk = nil

-- An explosion of a mod's own: a sound with no count is one sound, the preset's numbers only
-- for a name that has none by itself.
local X, heard = QM.Explosions, nil
local function snd(name) _G[name] = { clone = function() heard = name end } end
for _, n in ipairs({ "my_boom", "artySound1", "fragSound1" }) do snd(n) end
player.explosions = {}
X.register({ id = "t:one", sound = "my_boom" })
X.make("t:one", 0, 0)
check(heard == "my_boom", "one sound: " .. tostring(heard))
X.register({ id = "t:numbered", based_on = "artillery", sound = "artySound" })
X.make("t:numbered", 0, 0)
check(heard == "artySound1", "the preset's numbered sounds by name: " .. tostring(heard))
X.register({ id = "t:plain", based_on = "frag" })
X.make("t:plain", 0, 0)
check(heard == "fragSound1", "the preset's own")

-- Under the same roof: as frag and rifle_grenade when based on them.
X.register({ id = "t:rg", based_on = "rifleGrenadeExplosion" })
X.register({ id = "t:bomb", based_on = "bomb" })
check(__qm_blast_indoors({ tag = "t:plain" }) and __qm_blast_indoors({ tag = "t:rg" }), "based on frag or rifle_grenade")
check(not __qm_blast_indoors({ tag = "t:bomb" }) and not __qm_blast_indoors({ tag = "bombExplosion" }), "no other")
done()
"#,
    );
}

/// QM.Perks: new perks in the draw (with weights, classes and stable numbers), the game's
/// changed and taken out, held buffs, perk_gained, and old saves tidied.
#[test]
fn perks() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "buffs_runtime.lua",
            "perks_runtime.lua",
        ],
        r#"
function randNbr(n) return n end
local seq = {}
love = { math = { random = function(a, b) local v = table.remove(seq, 1) or 0.5 return v end } }
function buffer() end
function buffUpdate() end
noSkill = "blank"
party_icon = { "party image" }
function assignNextPerk(s) s.nextPerk = 1 end
player = { deployedTroops = {} }
--RUNTIMES--
local P = QM.Perks
local gained = {}
QM.Events.on("perk_gained", function(s, id, n) gained[#gained + 1] = id end)
local n = P.define("ef:party", { name = "Party Member", text = "Does not break.", icon = "party_icon",
  buff = "ef:steady", weight = 1, classes = { "rifle" } })
check(n >= 100000, "a number past the game's: " .. tostring(n))
check(P.number("ef:party") == n, "number by id")
P.byNumber[n] = nil P.defs["ef:party"] = nil P.order = {}
check(P.define("ef:party", { name = "Party Member" }) == n, "the same number again")
P.define("ef:party", { text = "Does not break.", icon = "party_icon", buff = "ef:steady", classes = { "rifle" } })
QM.Buffs.define("ef:steady", { pin_resist = 30 })

-- The game's list and texts, as love.load makes them.
perks = {}
for i = 1, 21 do perks[i] = "perk" .. i _G["perkText" .. i] = "Name" .. i .. ": text" .. i _G["perk_" .. i] = "img" .. i end
P.change("avenger", { remove = true })
P.change("slugger", { text = "throws farther" })
for i = 2, 21 do if i ~= 5 then P.change(i, { weight = 0 }) end end
P.apply()
check(perks[n] == "Party Member" and _G["perkText" .. n] == "Party Member: Does not break." and _G["perk_" .. n] == party_icon, "shown where the game looks")
check(perkText1 == "Name1: throws farther", "a game perk's text, its name kept: " .. tostring(perkText1))

-- The draw: only slugger (weight 1) and the party perk (rifle only) are left.
local rifle = { spec = "rifle", perks = {} }
seq = { 0.9 }
assignNextPerk(rifle)
check(rifle.nextPerk == n, "the party perk drawn: " .. tostring(rifle.nextPerk))
local medic = { spec = "medic", perks = {} }
seq = { 0.9 }
assignNextPerk(medic)
check(medic.nextPerk == 1, "a medic can't draw it")
medic.perks = { 1 }
assignNextPerk(medic)
check(medic.nextPerk == nil, "nothing left for him")

-- Given at promotion (the game appends nextPerk, then draws again): perk_gained, held buff.
rifle.perks[#rifle.perks + 1] = rifle.nextPerk
assignNextPerk(rifle)
check(gained[#gained] == "ef:party", "perk_gained: " .. tostring(gained[#gained]))
check(P.has(rifle, "ef:party") and not P.has(rifle, "slugger"), "has")
rifle.buff = {}
QM.Buffs.hold(rifle)
check(#rifle.buff == 1 and rifle.buff[1].pinResist == 30, "the perk's buff is held")
P.take(rifle, "ef:party")
QM.Buffs.hold(rifle)
check(#rifle.buff == 0, "and gone with it")
check(P.give(rifle, "slugger") and gained[#gained] == "slugger", "give")

-- A save with a perk whose mod is gone.
player.deployedTroops = { { perks = { 3, 123456 }, nextPerk = 123457 } }
P.tidy()
local d = player.deployedTroops[1]
check(#d.perks == 1 and d.perks[1] == 3 and d.nextPerk ~= 123457, "tidied")

-- qm.toml.
QM.Data.apply("mymod", { perks = { iron = { name = "Iron", buff = { damage_resist = 5 } }, mentor = { weight = 3 } } })
check(P.defs["mymod:iron"] and P.defs["mymod:iron"].buff == "mymod:perk_iron" and QM.Buffs.get("mymod:perk_iron"), "qm.toml perk and its buff")
check(P.game[6].weight == 3, "qm.toml game perk")

-- A qm.toml icon that names a file: the loader gives its full path as icon_file.
local path = os.tmpname()
local f = io.open(path, "wb") f:write("png bytes") f:close()
love.filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end }
love.graphics = { newImage = function(data) return { image = data.bytes } end }
QM.Data.apply("mymod", { perks = { badge = { name = "Badge", text = "A badge.", icon_file = path } } })
local badge = P.defs["mymod:badge"]
check(badge and badge.icon_image and badge.icon_image.image == "png bytes" and badge.icon_file == nil, "an icon file is loaded")
QM.Data.apply("mymod", { perks = { gone = { name = "Gone", text = "No file.", icon_file = path .. ".missing" } } })
check(P.defs["mymod:gone"] and P.defs["mymod:gone"].icon_image == nil, "a missing icon file leaves no image")
os.remove(path)

-- An icon file is shown at the size of the game's icon in its place, the first one's for a new
-- number; an icon that names an image keeps its size.
local inherited = {}
__qm_sprite_inherit = function(old, new, name) inherited[name] = { old, new } end
local four = { "four" }
P.change(4, { icon_image = four })
P.apply()
check(inherited.perk_4 and inherited.perk_4[1] == "img4" and inherited.perk_4[2] == four and perk_4 == four, "a game perk's icon file")
local bn = badge.number
check(inherited["perk_" .. bn] and inherited["perk_" .. bn][1] == "img1" and inherited["perk_" .. bn][2] == badge.icon_image, "a new perk's icon file")
check(inherited["perk_" .. n] == nil, "a named icon keeps its size")
P.apply()
check(inherited.perk_4[1] == "img4", "the game's icon is kept, not the one put in its place")
done()
"#,
    );
}

/// With no mod's perks or buffs: the game's draw is not wrapped, nothing is written to the save,
/// and buffs a removed mod left on soldiers come off as a battle starts.
#[test]
fn perks_and_buffs_with_no_mod() {
    run(
        &[
            "events_runtime.lua",
            "buffs_runtime.lua",
            "perks_runtime.lua",
        ],
        r#"
function buffer() end
function buffUpdate() end
function assignNextPerk(s) s.nextPerk = 1 end
local game_draw = assignNextPerk
player = { gameState = 0, deployedTroops = { { perks = { 3 }, buff = {
  { buffType = "Steady", qmBuff = "gone:steady", qmHeld = true, buffTimer = 999 },
  { buffType = "brave", qmBuff = "gone:brave", buffTimer = 999 },
  { buffType = "rally", buffTimer = 10 },
} } } }
--RUNTIMES--
QM.Events.tick()
local d = player.deployedTroops[1]
check(assignNextPerk == game_draw, "the game's draw is left alone")
check(d.qmPerkCount == nil, "nothing written to the save")
QM.Events.emit("game_loaded")
check(d.qmPerkCount == nil, "nor on load")
check(#d.buff == 1 and d.buff[1].buffType == "rally", "a removed mod's buffs off, the game's kept: " .. #d.buff)
done()
"#,
    );
}

/// QM.Abilities: new abilities in the offer (weights, stable numbers), the game's changed and
/// taken out, using one (timer, cooldown by rarity), a vehicle, a squad buff, an ordnance armed
/// and called in, and old saves tidied.
#[test]
fn abilities() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "buffs_runtime.lua",
            "vehicles_runtime.lua",
            "abilities_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
local seq = {}
love = { math = { random = function() return table.remove(seq, 1) or 0.5 end } }
function buffer() end
function buffUpdate() end
function distanceCheck() return 0 end
noSkill = { "blank" }
kat_icon = { "kat" }
anounced = {}
function anounceStuff(t) anounced[#anounced + 1] = t end
buffSound = { clone = function() return { play = function() end } end }
poop = buffSound
function standarize() end
function spawnSherman() player.deployedVehicles[#player.deployedVehicles + 1] = { tag = "sherman", operationalTimer = 240 } end
player = { skill = {}, skillPick = {}, deployedTroops = {}, deployedVehicles = {}, screenx = 0, screeny = 0, delayedAction = {} }
for i = 1, 12 do player.skill[i] = { name = "", id = 0, rarity = 0, timer = 0 } end
function shuffleAbilities() for i = 1, 3 do player.skillPick[i] = { id = 7, rarity = 1, timer = 0 } end end
for i = 1, 34 do _G["playerSkillText_" .. i] = "Ability" .. i .. ": does " .. i end
--RUNTIMES--
local A = QM.Abilities
local G = QM.Ordnance
local barrage = G.register({ id = "t:katyusha", kind = "artillery", shots = 12 })
called = nil
G.callIn = function(g, x, y, dude) called = { shots = g.shots, x = x, y = y } return true end
QM.Buffs.define("t:ura", { pin_resist = 50 })

local kat = A.define("t:katyusha", { name = "Katyusha", text = "Rockets.", icon = "kat_icon",
  ordnance = "t:katyusha", per_rarity = { shots = 4, cooldown = -60 } })
local tank = A.define("t:tanks", { name = "Tanks", vehicle = "sherman", minutes = 4, per_rarity = { minutes = 1 } })
local ura = A.define("t:ura", { name = "Ura", buff = "t:ura", time = 20, cooldown = 600 })
check(kat >= 100000 and A.number("t:katyusha") == kat, "a number of its own")
check(_G["playerSkillText_" .. kat] == "Katyusha: Rockets." and _G["skillText_" .. kat] == "Katyusha" and _G["playerSkillIcon" .. kat] == kat_icon, "shown where the game looks")
check(_G["playerSkillIcon" .. tank] == noSkill, "no icon: a blank one")
A.change("mortars", { name = "120mm Mortars" })
check(playerSkillText_5 == "120mm Mortars: does 5" and skillText_5 == "120mm Mortars", "a game ability renamed: " .. tostring(playerSkillText_5))

-- The offer: everything out but the three new ones; weights pick among them by order.
for i = 1, 35 do A.change(i, { remove = true }) end
seq = { 0.1, 0.5, 0.9 }
shuffleAbilities()
check(player.skillPick[1].id == kat and player.skillPick[2].id == tank and player.skillPick[3].id == ura,
  "offered: " .. player.skillPick[1].id .. " " .. player.skillPick[2].id .. " " .. player.skillPick[3].id)

-- Used: the vehicle, at rarity 3 (4 + 2 minutes), and the cooldown.
player.skill[1] = { name = "Tanks", id = tank, rarity = 3, timer = 0 }
_G["performPlayerSkill" .. tank](1)
local v = player.deployedVehicles[#player.deployedVehicles]
check(v and v.operationalTimer == 360 and player.skill[1].timer == 1800, "vehicle sent: " .. tostring(v and v.operationalTimer))
_G["performPlayerSkill" .. tank](1)
check(#player.deployedVehicles == 1, "not ready again")

-- The squad buff.
player.deployedTroops = { { faction = "allied", health = 100, dead = 0, buff = {} }, { faction = "axis", health = 100, dead = 0, buff = {} } }
player.skill[2] = { name = "Ura", id = ura, rarity = 1, timer = 0 }
_G["performPlayerSkill" .. ura](2)
check(#player.deployedTroops[1].buff == 1 and player.deployedTroops[1].buff[1].buffTimer == 20 and #player.deployedTroops[2].buff == 0, "the squad's buff")
check(player.skill[2].timer == 600, "its cooldown")

-- Ordnance: armed, then the click calls it in with rarity 2's shots (12 + 4).
player.skill[3] = { name = "Katyusha", id = kat, rarity = 2, timer = 0 }
_G["performPlayerSkill" .. kat](3)
check(mousePrompt == barrage.prompt and mousePromptLock == 1, "armed")
check(G.click(100, 200) == true and called and called.shots == 16 and called.x == 100, "called in")
check(player.skill[3].timer == 1740 and mousePrompt == 0, "cooldown less 60 per tier")

-- qm.toml: an ability names the mod's own [[ordnance]] by its short id.
local own = G.register({ id = "mymod:shells", kind = "artillery", shots = 3 })
QM.Data.apply("mymod", { abilities = { shells = { name = "Shells", text = "Shells.", ordnance = "shells" } } })
local shells = A.number("mymod:shells")
player.skill[4] = { name = "Shells", id = shells, rarity = 1, timer = 0 }
_G["performPlayerSkill" .. shells](4)
check(mousePrompt == own.prompt, "a short id is the mod's own ordnance")

-- A buff written in place, from Lua.
local brave = A.define("t:brave", { name = "Brave", buff = { pin_resist = 30 }, time = 15 })
player.deployedTroops[1].buff = {}
player.skill[4] = { name = "Brave", id = brave, rarity = 1, timer = 0 }
_G["performPlayerSkill" .. brave](4)
local got = player.deployedTroops[1].buff[1]
check(got and got.pinResist == 30 and got.buffTimer == 15, "a buff table is a buff")

-- An ordnance on the clicked spot, and a heal at a place of its own.
QM.Conditions = { place = function(at) if at == "squad" then return 500, 300 end return 0, 0 end }
local relief = A.define("t:relief", { name = "Relief", ordnance = "t:katyusha", heal = { at = "squad", radius = 100 } })
player.deployedTroops = { { faction = "allied", health = 50, maxHealth = 100, dead = 0, x = 510, y = 300, buff = {} },
  { faction = "allied", health = 50, maxHealth = 100, dead = 0, x = 100, y = 200, buff = {} } }
player.skill[4] = { name = "Relief", id = relief, rarity = 1, timer = 0 }
_G["performPlayerSkill" .. relief](4)
G.click(100, 200)
check(called.x == 100 and player.deployedTroops[1].health == 100 and player.deployedTroops[2].health == 50,
  "the rounds on the click, the heal at the squad")
QM.Conditions = nil

-- A save with an ability whose mod is gone.
player.skill[4] = { name = "Gone", id = 123456, rarity = 2, timer = 5 }
player.skillPick[1].id = 123457
A.tidy()
check(player.skill[4].id == 0 and player.skill[4].name == "" and player.skillPick[1].id ~= 123457, "tidied")

-- An icon file is shown at the size of the game's icon in its place, the first one's for a new
-- number. The game's icons come in love.load, after the first applies.
local inherited = {}
__qm_sprite_inherit = function(old, new, name) inherited[name] = { old, new } end
for i = 1, 34 do _G["playerSkillIcon" .. i] = { "game" .. i } end
local two, own_icon = { "two" }, { "own" }
A.change(2, { icon_image = two })
local drone = A.define("t:drone", { name = "Drone", icon_image = own_icon })
A.apply()
check(inherited.playerSkillIcon2 and inherited.playerSkillIcon2[1][1] == "game2" and playerSkillIcon2 == two, "a game ability's icon file")
check(inherited["playerSkillIcon" .. drone] and inherited["playerSkillIcon" .. drone][1][1] == "game1", "a new ability's icon file")
check(inherited["playerSkillIcon" .. kat] == nil, "a named icon keeps its size")
done()
"#,
    );
}

/// QM.Vehicles spawns every vehicle the lint knows a spawn function for, by the same function.
#[test]
fn vehicle_spawns_are_the_lints() {
    let spawns = qm_schema::faction::vanilla::VEHICLE_SPAWNS;
    let list: String = spawns
        .iter()
        .map(|(tag, f, xy)| format!("{{ \"{tag}\", \"{f}\", {xy} }},\n"))
        .collect();
    run(
        &["events_runtime.lua", "vehicles_runtime.lua"],
        &r#"
player = { deployedVehicles = {} }
--RUNTIMES--
local V = QM.Vehicles
local list = { LIST }
local known = {}
for _, e in ipairs(list) do
  local tag, fn, xy = e[1], e[2], e[3]
  known[tag] = true
  local sp = V.SPAWN[tag]
  check(sp and sp.fn == fn and (sp.xy or false) == xy, tag .. " is spawned by " .. fn)
  _G[fn] = function() player.deployedVehicles[#player.deployedVehicles + 1] = { tag = tag } end
  local v = V.spawn(tag)
  check(v and v.tag == tag, "spawn(" .. tag .. ")")
end
for tag in pairs(V.SPAWN) do check(known[tag], tag .. " is in VEHICLE_SPAWNS") end
done()
"#
        .replace("LIST", &list),
    );
}

/// 2.4.0 item 6: an ability's reveal, heal (on a clicked spot), reinforce and uses, a game
/// ability's uses counted when its timer starts, and a new battle giving them back.
#[test]
fn ability_kinds() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "abilities_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
said = {}
function anounceStuff(t) said[#said + 1] = t end
allSpotTxt = "All enemies have been spotted!!"
stabilized = "stabilized"
heals = 0
healSound = { clone = function() return { play = function() heals = heals + 1 end } end }
function floatyText() end
function alliedFrontLine() return 800 end
function hasBuffByTag(tag, s) return tag == "stealth" and s.stealth end
function unstealth(s) s.stealth = false end
nextId = 0
function createAlliedSoldier(d)
  nextId = nextId + 1
  d.id, d.faction, d.health, d.maxHealth, d.dead, d.weapon, d.tag, d.promo = nextId, "allied", 100, 100, 0, {}, "allied", 0
end
function weaponCreator(w, tag) w.tag = tag end
function getRandomAlliedGun() return "thompson" end
function batiseur() return "Pvt Joe" end
specID, specDisplay = -5, 1
function specClick(spec)
  for _, d in ipairs(player.deployedTroops) do
    if d.id == specID then d.spec = spec d.promo = d.promo - 1 if spec == "medic" then weaponCreator(d.weapon, "m1") end end
  end
  specDisplay, specID, buttoned = 0, -99, 1
end
fired = 0
function performPlayerSkill5(slot) fired = fired + 1 mousePrompt = 18 end
player = { gameState = 1, landed = 1, screenx = 0, screeny = 0, endLine = 3000, skill = {},
  deployedTroops = {}, deployedVehicles = {} }
--RUNTIMES--
local A = QM.Abilities
local G = QM.Ordnance
local E = QM.Events
player.gameState = 0
E.tick()
local function last() return said[#said] end

-- reveal, growing with rarity.
local spot = A.define("t:spot", { name = "SPOT", reveal = 30, per_rarity = { reveal = 5 } })
player.deployedTroops = {
  { faction = "axis", x = 2000, y = 300, health = 100, dead = 0, flagged = 0, stealth = true },
  { faction = "axis", x = 2100, y = 300, health = 100, dead = 1, flagged = 0 },
}
player.deployedVehicles = { { faction = "axis", dead = 0, flagged = 0 }, { faction = "allied", dead = 0, flagged = 0 } }
player.skill[1] = { id = spot, timer = 0, rarity = 2 }
_G["performPlayerSkill" .. spot](1)
local t = player.deployedTroops
check(t[1].flagged == 35 and t[1].stealth == false and t[2].flagged == 0, "reveal marks the living enemy: " .. t[1].flagged)
check(player.deployedVehicles[1].flagged == 35 and player.deployedVehicles[2].flagged == 0, "and his vehicles")
check(player.skill[1].timer == 1800 and last() == allSpotTxt, "used: " .. tostring(last()))

-- heal on a clicked spot, two uses.
local med = A.define("t:air_ambulance", { name = "Air ambulance", heal = { radius = 100 }, uses = 2, cooldown = 0 })
player.deployedTroops = {
  { faction = "allied", x = 100, y = 100, health = 5, maxHealth = 100, dead = 0, state = "dead", frangibled = 1 },
  { faction = "allied", x = 130, y = 100, health = 50, maxHealth = 120, dead = 0, state = "idle" },
  { faction = "allied", x = 500, y = 500, health = 20, maxHealth = 100, dead = 0, state = "idle" },
  { faction = "allied", x = 100, y = 120, health = 0, maxHealth = 100, dead = 1, state = "dead" },
  { faction = "axis", x = 110, y = 100, health = 30, maxHealth = 100, dead = 0, state = "idle" },
}
t = player.deployedTroops
player.skill[2] = { id = med, timer = 0, rarity = 1 }
_G["performPlayerSkill" .. med](2)
check(mousePrompt == A.prompt and G.byPrompt[A.prompt] ~= nil, "armed for a spot")
check(G.click(900, 900) == true and last() == "No one to heal there" and A.uses_left("t:air_ambulance") == 2, "nobody there: not used")
_G["performPlayerSkill" .. med](2)
check(G.click(100, 100) == true and mousePrompt == 0, "the click is taken")
check(t[1].health == 100 and t[1].state == "idle" and t[1].frangibled == 0, "the downed one gets up: " .. t[1].health)
check(t[2].health == 120 and t[3].health == 20 and t[4].health == 0 and t[5].health == 30, "only the living of the side in reach")
check(heals == 1 and A.uses_left("t:air_ambulance") == 1 and last() == "Air ambulance: 1 left this battle", "one use: " .. tostring(last()))
_G["performPlayerSkill" .. med](2)
G.click(500, 500)
check(t[3].health == 100 and A.uses_left("t:air_ambulance") == 0 and last() == "Air ambulance: none left this battle", "the second")
mousePrompt = 0
_G["performPlayerSkill" .. med](2)
check(mousePrompt == 0 and last() == "Air ambulance: none left this battle", "then refused")

-- heal by an amount at once for all: one still down stops bleeding.
local aid = A.define("t:aid", { name = "AID", heal = { amount = 3, at = "all" } })
t[1].health, t[1].state = 4, "dead"
t[3].health = 90
player.skill[3] = { id = aid, timer = 0, rarity = 1 }
_G["performPlayerSkill" .. aid](3)
check(t[1].health == 7 and t[1].noBleed == 1 and t[1].state == "dead" and t[3].health == 93, "by 3, everywhere: " .. t[1].health)

-- reinforce from the start line, of a unit and a class.
local qrf = A.define("t:qrf", { name = "QRF", reinforce = { soldiers = { { unit = "grunt", class = "medic", count = 2 }, { count = 1 } } } })
local before = #player.deployedTroops
player.skill[4] = { id = qrf, timer = 0, rarity = 1 }
_G["performPlayerSkill" .. qrf](4)
local new = {}
for i = before + 1, #player.deployedTroops do new[#new + 1] = player.deployedTroops[i] end
check(#new == 3, "three came: " .. #new)
check(new[1].tag == "grunt" and new[2].tag == "grunt" and new[3].tag == "allied", "their units")
check(new[1].spec == "medic" and new[1].weapon.tag == "m1" and new[1].promo == 0 and new[3].spec == nil and new[3].weapon.tag == "thompson", "their classes")
check(new[1].playerControlled == 0 and new[1].npc == 1 and new[1].targetx == 800 and new[1].name == "Pvt Joe", "led by the AI to the front")
check(specID == -5 and specDisplay == 1, "the class menu as it was")

-- A game ability's uses: refused when used up, counted when its timer starts.
A.change("mortars", { uses = 1 })
player.skill[5] = { id = 5, timer = 0, rarity = 1 }
E.tick()
performPlayerSkill5(5)
check(fired == 1, "the game's own runs")
E.tick()
check(A.uses_left("mortars") == 1, "not used until its timer starts")
player.skill[5].timer = 1800
E.tick()
check(A.uses_left("mortars") == 0 and last() == "mortars: none left this battle", "used: " .. tostring(last()))
player.skill[5].timer = 0
E.tick()
performPlayerSkill5(5)
check(fired == 1, "then refused")

-- A game ability's cooldown, per_rarity.cooldown, sound and announce, with no effect of a mod's.
rang = 0
bell = { clone = function() return { play = function() rang = rang + 1 end } end }
function performPlayerSkill4(slot) fired = fired + 1 player.skill[slot].timer = 1800 end
function performPlayerSkill6(slot) player.skill[slot].timer = 1800 end
A.change("sherman", { cooldown = 600, per_rarity = { cooldown = -60 }, sound = "bell", announce = "Armor on the way" })
A.change("greyhound", { per_rarity = { cooldown = -100 } })
player.skill[6] = { id = 4, timer = 0, rarity = 3 }
player.skill[7] = { id = 6, timer = 0, rarity = 2 }
E.tick()
fired = 0
performPlayerSkill4(6)
performPlayerSkill6(7)
E.tick()
check(fired == 1 and player.skill[6].timer == 480, "its own cooldown, less 60 a tier: " .. player.skill[6].timer)
check(rang == 1 and last() == "Armor on the way", "its sound and its line")
check(player.skill[7].timer == 1700, "the game's cooldown, less 100 a tier: " .. player.skill[7].timer)
player.skill[6].timer = 479
E.tick()
check(player.skill[6].timer == 479 and rang == 1, "once each use")
player.skill[6], player.skill[7] = nil, nil
fired = 1

-- A new battle gives the uses back.
player.gameState = 1
E.tick()
player.gameState = 0
E.tick()
check(A.uses_left("t:air_ambulance") == 2 and A.uses_left("mortars") == 1, "a new battle")

-- A battle left and gone back to keeps the count. The first second may pass before battle_start.
local function start(time)
  player.gameState = 1
  E.tick()
  player.missionTime, player.gameState = time, 0
  E.tick()
end
player.qmAbilityUses = { [5] = 1 }
player.skill[5].timer = 0
start(240)
check(A.uses_left("mortars") == 0, "a battle gone back to: " .. tostring(A.uses_left("mortars")))
-- The timers seen before are not this battle's: one that runs now was not started now.
player.qmAbilityUses = nil
player.gameState = 1
E.tick()
player.skill[5].timer = 900
player.gameState = 0
E.tick()
E.tick()
check(A.uses_left("mortars") == 1, "a timer already running is no use")
player.qmAbilityUses = { [5] = 1 }
start(1)
check(A.uses_left("mortars") == 1, "a new battle whose first second has passed")
done()
"#,
    );
}

/// A two-sided file's [resources] are both sides' unless they name one; one side's file keeps
/// them to its side. A German vehicle's call signs come as it spawns.
#[test]
fn faction_resources_and_call_signs() {
    run(
        &["events_runtime.lua", "resources_runtime.lua", "vehicles_runtime.lua", "faction_runtime.lua"],
        r#"
love = {}
player = { deployedTroops = {}, deployedVehicles = {} }
function standarize() end
--RUNTIMES--
local R = __qm_factions_runtime
local ally, german = { faction = "allied", tag = "allied" }, { faction = "axis", tag = "axis" }
local grit = { grit = {}, dread = { side = "axis" } }
local two = { allied = { id = "two", mod_id = "m", replaces = "allied", resources = grit }, axis = { id = "two", mod_id = "m", replaces = "axis", resources = grit } }
R.factions.allied, R.factions.axis = two.allied, two.axis
R.load_resources(two.allied)
R.load_resources(two.axis)
check(QM.Resources.has(ally, "two:grit") and QM.Resources.has(german, "two:grit"), "both sides'")
check(not QM.Resources.has(ally, "two:dread") and QM.Resources.has(german, "two:dread"), "one that names a side is that side's")
R.factions.axis = { id = "other", mod_id = "o", replaces = "axis" }
R.load_resources({ id = "one", mod_id = "m", replaces = "allied", resources = grit })
check(QM.Resources.has(ally, "one:grit") and not QM.Resources.has(german, "one:grit"), "beside another mod's side: its own")

R.load_vehicles({ id = "one", vehicles = { { tag = "tiger", call_signs = { "Brunhilde" } }, { tag = "sherman", call_signs = { "Lucky" }, spawner = "spawnSherman" } } })
local v = { tag = "tiger", faction = "axis", health = 100 }
standarize(v)
check(v.callSign == "Brunhilde", "a Tiger's call sign")
check(QM.Vehicles.get("sherman") == nil, "one the game names goes by its spawn function")
done()
"#,
    );
}

/// A faction's on_soldier_created: each new soldier of a held side once, when the game is done
/// with him, by the unit he became.
#[test]
fn faction_soldier_hook() {
    run(
        &["events_runtime.lua", "faction_runtime.lua"],
        r#"
love = {}
player = { gameState = 1, deployedTroops = { { faction = "allied", tag = "allied" } } }
function createAlliedSoldier(d) d.faction, d.tag, d.speed = "allied", "allied", 20 end
--RUNTIMES--
local R = __qm_factions_runtime
R.factions.allied = { id = "red", mod_id = "red" }
local seen = {}
R.hooks[1] = { __faction = R.factions.allied, on_soldier_created = function(d, unit, side) seen[#seen + 1] = unit .. "/" .. side d.speed = d.speed + 5 end }
R.wrap_soldiers()
local function make(tag, more)
  local d = {}
  player.deployedTroops[#player.deployedTroops + 1] = d
  createAlliedSoldier(d)
  d.tag, d.speed = tag, 40
  for k, v in pairs(more or {}) do d[k] = v end
  return d
end
local p = make("para")
make("sarge") make("allied") make("grunt", { qmUnit = "tank_crew" }) make("axis", { faction = "axis" })
QM.Events.tick()
QM.Events.tick()
check(table.concat(seen, " ") == "para/allied sarge/allied base/allied tank_crew/allied", table.concat(seen, " "))
check(p.speed == 45, "what the hook sets stays")
done()
"#,
    );
}

/// soldier_spawned: once per soldier, after the code that made him, with his kind; soldiers
/// read from a save are not new.
#[test]
fn soldier_spawned() {
    run(
        &["events_runtime.lua"],
        r#"
player = { gameState = 1, deployedTroops = { { faction = "allied", name = "already here" } } }
function spawnAxisTroops(x, y, spec)
  local d = { faction = "axis", x = x, y = y, health = 50, spec = "" }
  if spec == "dead" then d.state = "dead" end
  player.deployedTroops[#player.deployedTroops + 1] = d
end
function createAxisCrew(x, y) spawnAxisTroops(x, y, "") player.deployedTroops[#player.deployedTroops].tag = "crew" end
function createGrunt(x, y) player.deployedTroops[#player.deployedTroops + 1] = { faction = "allied", tag = "grunt" } end
function abandonDecision(v) createGrunt(v.x, v.y) createGrunt(v.x, v.y) return "left" end
--RUNTIMES--
local E = QM.Events
local seen = {}
E.on("soldier_spawned", function(d, kind)
  seen[#seen + 1] = { d = d, kind = kind, health = d.health, tag = d.tag }
  if d.tag == "officer" then table.remove(player.deployedTroops, 1) end
  if d.copyMe then spawnAxisTroops(d.x + 10, d.y, "") end
end, "t")
E.tick()
check(#seen == 0, "a soldier there before anyone listened is not new")

spawnAxisTroops(100, 200, "")
player.deployedTroops[#player.deployedTroops].tag = "officer"   -- the caller fills him in
spawnAxisTroops(0, 0, "dead")
createAxisCrew(5, 5)
check(#seen == 0, "nothing while the game is still making them")
E.tick()
check(#seen == 3 and seen[1].kind == "soldier" and seen[1].tag == "officer", "after the caller: " .. #seen)
check(seen[2].kind == "corpse" and seen[3].kind == "crew", "a corpse and a crewman")
check(#player.deployedTroops == 3 and player.deployedTroops[1].tag == "officer", "a handler removed one safely")
E.tick()
check(#seen == 3, "once each")

check(abandonDecision({ x = 1, y = 1 }) == "left", "the game's bail-out returns as before")
E.tick()
check(#seen == 5 and seen[4].kind == "crew" and seen[5].kind == "crew" and seen[4].tag == "grunt", "an Allied tank's crew")

spawnAxisTroops(300, 300, "")
player.deployedTroops[#player.deployedTroops].copyMe = true
E.tick()
check(#seen == 6, "a copy made in a handler waits for the next frame")
E.tick()
check(#seen == 7 and seen[7].d.x == 310, "and comes then")

player.deployedTroops[#player.deployedTroops + 1] = { faction = "axis", fromSave = true }
E.loading("saveMNB3.lua")
E.tick()
check(#seen == 7, "a save read in: its soldiers are not new")

-- The game's own save store: a profile read only to look at it changes nothing; once it is
-- the one in play, its soldiers are not new and the game is loaded.
local loaded = {}
E.on("game_loaded", function(f) loaded[#loaded + 1] = f end, "t")
local read = { gameState = 1, deployedTroops = { { faction = "allied", fromSave = true } } }
E.loading("saveMNB2.lua", read)
E.tick()
check(#seen == 7 and #loaded == 0, "only looked at")
local before = player
player = read
E.tick()
check(#seen == 7, "in play: its soldiers are not new")
check(#loaded == 1 and loaded[1] == "saveMNB2.lua", "the game is loaded, once it is in play")
player = before
E.tick()
check(#loaded == 1, "told once")
done()
"#,
    );
}

/// QM.Events.after: once, by the battle's clock (not while it stands still), protected, dropped
/// when the battle ends, and counted from the next battle's start when set between battles.
#[test]
fn events_after() {
    run(
        &["events_runtime.lua"],
        r#"
player = { gameState = 1, missionTime = 0 }
--RUNTIMES--
local E = QM.Events
local ran = {}
E.tick()
player.gameState = 0
E.tick()
E.after(30, function() ran[#ran + 1] = "a" end, "t")
local id = E.after(10, function() ran[#ran + 1] = "b" end, "t")
E.after(5, function() error("boom") end, "t")
E.after(0, function() ran[#ran + 1] = "now" end, "t")
E.tick()
check(#ran == 1 and ran[1] == "now", "0: at once")
player.missionTime = 9
E.tick()
E.tick()
check(#ran == 1, "a failing one is logged, the rest wait: " .. #ran)
check(E.off(id), "off() cancels one")
player.missionTime = 30
E.tick()
E.tick()
check(#ran == 2 and ran[2] == "a", "the 30 second one, once: " .. table.concat(ran, ","))
E.after(5, function() ran[#ran + 1] = "late" end, "t")
player.gameState = 1
E.tick()
player.gameState = 0
player.missionTime = 100
E.tick()
check(#ran == 2 and #E.timers == 0, "dropped with the battle")
-- Set between battles: counted from the next battle's start, not from the last one's clock.
player.gameState = 1
E.tick()
E.after(5, function() ran[#ran + 1] = "between" end, "t")
player.missionTime = 0   -- the game resets it as the battle starts
player.gameState = 0
E.tick()
player.missionTime = 4
E.tick()
check(#ran == 2, "not before its seconds: " .. table.concat(ran, ","))
player.missionTime = 5
E.tick()
check(#ran == 3 and ran[3] == "between", "five seconds into the next battle")
check(E.after(5, "x") == nil, "needs a function")
done()
"#,
    );
}

/// The settings templates' Lua, as the wiki's "Settings, keybinds and menus" shows it: Double XP
/// through the game's giveXp, the rally keybind's order (battles only, selected soldiers only,
/// what the game's move order sets), and the custom screen's two buttons.
#[test]
fn settings_templates() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let body = r#"
player = { gameState = 1, missionTime = 0, screenx = 100, screeny = 10, deployedTroops = {}, landed = 1 }
--RUNTIMES--
pause = 0
local sane = 0
function sanityCheck(s) sane = sane + 1 end
local given = {}
function giveXp(dude, xp) given[#given + 1] = xp end
QM.settings = { example_mod = { double_xp = false } }
dofile([[@DIR@/options/options.lua]])
giveXp({}, 5)
QM.settings.example_mod.double_xp = true
giveXp({}, 5)
check(given[1] == 5 and given[2] == 10, "Double XP doubles only while on: " .. tostring(given[2]))
-- The rally order.
love = { mouse = { getX = function() return 500 end, getY = function() return 300 end }, graphics = { printf = function() end } }
function randNbr(n) return 50 end           -- the middle of the spread
local a = { selected = true, playerControlled = 1, onFire = 0, pinned = 0, state = "firing", targetx = 0, targety = 0 }
local b = { selected = false, playerControlled = 1, onFire = 0, pinned = 0, targetx = 0, targety = 0 }
local c = { selected = true, playerControlled = 1, onFire = 2, pinned = 0, targetx = 0, targety = 0 }
local d = { selected = true, playerControlled = 1, onFire = 0, pinned = 1, state = "prone", targetx = 0, targety = 0 }
player.deployedTroops = { a, b, c, d }
dofile([[@DIR@/keybind/keybind.lua]])
ExampleMod.onRally()
check(a.targetx == 0, "not outside a battle")
player.gameState, pause = 0, 1
ExampleMod.onRally()
check(a.targetx == 0, "not while paused")
pause, player.landed = 0, 0
ExampleMod.onRally()
check(a.targetx == 0, "not before the squad is off the boat")
player.landed = 1
ExampleMod.onRally()
check(sane == 2, "the game's sanityCheck for each soldier who goes: " .. sane)
check(a.targetx == 600 and a.targety == 310 and a.state == "idle" and a.stateTimer == 0.3, "a selected soldier goes, as on a click")
check(b.targetx == 0 and c.targetx == 0, "not the unselected or the burning")
check(d.targetx == 600 and d.state == "prone", "a pinned one goes without standing up")
-- The custom screen.
local drawFn, buttonsFn
QM.Menu = { allocatePage = function(mod, id, draw, btns) drawFn, buttonsFn = draw, btns return 101 end }
Button = { new = function(x, y, w, h, label) return { label = label } end }
buttons = {}
dofile([[@DIR@/mod-operations/operations.lua]])
buttonsFn()
check(#buttons == 2 and buttons[1].label == "example_mod_back" and buttons[2].label == "example_mod_reset", "two buttons")
player.gameState = 1 QM.Events.tick()
player.gameState = 0 QM.Events.tick()
player.gameState = 1 QM.Events.tick()
local shown = {}
love.graphics.printf = function(t) shown[#shown + 1] = t end
drawFn()
check(shown[2] == "Battles fought: 1", "a battle counted: " .. tostring(shown[2]))
example_mod_resetButton()
shown = {} drawFn()
check(shown[2] == "Battles fought: 0", "the count starts again")
local opened
QM.Page = { open = function(tab) opened = tab end }
menuPage = 101 example_mod_backButton()
check(opened == "pages", "back to QuarterMaster's page, on Mod pages")
done()
"#
    .replace("@DIR@", &dir.display().to_string());
    run(&["events_runtime.lua"], &body);
}

/// The code-recipes template's Lua, as the wiki's "Code recipes" shows it, against stand-ins
/// made like the game's: the timer, the box drawn with the camera's offset, the button put back
/// only when the game makes its list again, its click and the prompt it sets, the click on the
/// map after it (sandbags at the map spot, the game's own click code locked out), and the
/// reinforcements at waves 5 and 10.
#[test]
fn code_recipes_template() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/code-recipes/recipes.lua");
    let body = r#"
player = { gameState = 1, missionTime = 0, gameType = 1, mnb2SubGame = 0, screenx = 300, screeny = 20, currentWave = 1 }
--RUNTIMES--
unpack = unpack or table.unpack          -- the game's LuaJIT has it
said, drawn, placed, spawned = {}, {}, {}, {}
function anounceStuff(t) said[#said + 1] = t end
love = { graphics = { setColor = function() end, rectangle = function(m, x, y, w, h) drawn[#drawn + 1] = { x = x, y = y } end,
  printf = function(t) drawn[#drawn + 1] = { text = t } end } }
function drawState0() drawn[#drawn + 1] = { game = true } end
butCpt, buttons = 0, {}
function buttonEngine(dt) butCpt = butCpt + dt if butCpt > 0.05 then buttons = { { label = "game" } } butCpt = 0 end end
Button = { new = function(x, y, w, h, label) return { X = x, Y = y, width = w, height = h, label = label } end }
played, refused = 0, 0
buildSound = { clone = function() return { play = function() played = played + 1 end } end }
function noTp() refused = refused + 1 mousePrompt = 0 end
function floatyText(s, t) s.said = t end
player.tp = 5
QM.Map = { place = function(o, x, y) placed[#placed + 1] = { o = o, x = x, y = y } end }
QM.Vehicles = { spawn = function(tag) spawned[#spawned + 1] = tag end }
QM.Waves = { spawn = function(e) spawned[#spawned + 1] = e.units[1].unit .. e.units[1].count end }
mousePrompt, mousePromptLock, buttoned = 0, 0, 0
selectionX, selectionY = 100, 200
function distanceCheck(a, b, c, d) return math.sqrt((a - c) ^ 2 + (b - d) ^ 2) end
local M = dofile([[@FILE@]])
-- The timer.
player.gameState = 0 QM.Events.tick()
player.missionTime = 31 QM.Events.tick()
check(said[1] == "EXAMPLE MOD: 30 MORE SECONDS", "the message after 30 seconds")
player.missionTime = 62 QM.Events.tick()
check(#said == 2, "and again 30 seconds later: " .. #said)
-- The box, over the game's drawing, where the camera is.
drawState0(0.016)
check(drawn[1].game and drawn[2].x == 1480 and drawn[2].y == 580 and drawn[3].text == "SANDBAGS", "drawn after the game, moved with the camera")
-- The button: once each time the game makes its list again.
buttonEngine(0.06)
check(#buttons == 2 and buttons[2].label == "example_mod_sandbags" and buttons[2].X == 1480, "added as the list is made again")
buttonEngine(0.01)
check(#buttons == 2, "not again until the next list")
buttonEngine(0.06)
check(#buttons == 2, "back in the new list")
-- A click on it, as the game dispatches one: <label>Button().
_G[buttons[2].label .. "Button"]()
check(buttoned == 1 and mousePrompt == 5101 and mousePromptLock == 1, "the click waits for the next one")
mousePromptLock = 0                       -- the game's love.mousereleased ends with this
selectionX = 400                          -- pressed far away: the end of a drag
M.released(100, 200, 1)
check(#placed == 0 and mousePrompt == 5101, "a drag does not place")
selectionX = 100
M.released(100, 200, 1)
check(placed[1] and placed[1].o == "sandBags" and placed[1].x == 400 and placed[1].y == 220, "sandbags at the map spot")
check(mousePrompt == 0 and mousePromptLock == 1, "the game's own click code is locked out")
check(player.tp == 3 and played == 1, "2 tactical points paid, and the game's building sound")
mousePromptLock = 0
M.released(100, 200, 1)
check(#placed == 1, "once")
example_mod_sandbagsButton()
mousePromptLock = 0
M.released(100, 200, 2)
check(#placed == 1 and mousePrompt == 0, "a right click puts the button away")
player.tp = 1
example_mod_sandbagsButton() mousePromptLock = 0
M.released(100, 200, 1)
check(#placed == 1 and refused == 1 and player.tp == 1, "not enough tactical points: the game's refusal")
player.gameType = 0
example_mod_sandbagsButton() mousePromptLock = 0
M.released(100, 200, 1)
check(#placed == 2 and player.tp == 1, "free in the Campaign")
player.gameType = 1
-- The wounded patched up at each wave.
local hurt = { playerControlled = 1, health = 50, maxHealth = 100 }
local out = { playerControlled = 1, health = 8, maxHealth = 100 }
local foe = { playerControlled = 0, health = 50, maxHealth = 100 }
local near = { playerControlled = 1, health = 95, maxHealth = 100 }
player.deployedTroops = { hurt, out, foe, near }
-- Reinforcements.
QM.Events.emit("wave_start", 5)
QM.Events.emit("wave_start", 10)
QM.Events.emit("wave_start", 11)
check(spawned[1] == "sherman" and spawned[2] == "ss4" and #spawned == 2, "a Sherman at wave 5 and four SS at 10")
check(hurt.health == 80 and hurt.said == "+10", "the wounded patched up at each of three waves")
check(out.health == 8 and foe.health == 50 and near.health == 100, "not one out of action, not the enemy, not past full")
done()
"#
    .replace("@FILE@", &file.display().to_string());
    run(&["events_runtime.lua"], &body);
}

/// The game-modes template's Lua, as the wiki's "Game modes" page shows it: each mode by name,
/// a weapon changed in Trench mode only and put back after the battle, and tactical points
/// doubled in Special operation only.
#[test]
fn game_modes_template() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/game-modes/modes.lua");
    let body = r#"
player = { gameState = 1, missionTime = 0, gameType = 0, mnb2SubGame = 0, tp = 0 }
--RUNTIMES--
local set, cleared = {}, {}
QM.Weapons = { set = function(tag, keys) set[tag] = keys end, clear = function(tag) set[tag] = nil cleared[tag] = true end }
function giveTp(nbr) player.tp = player.tp + nbr end
dofile([[@FILE@]])
local M = QM.Mode
local function battle(gameType, sub)
  player.gameType, player.mnb2SubGame = gameType, sub
  player.gameState = 1 QM.Events.tick()
  player.gameState = 0 QM.Events.tick()
end
local function stop() player.gameState = 1 QM.Events.tick() end
battle(0, 8)
check(M.name() == "campaign", "the Campaign, whatever mnb2SubGame holds")
check(set.m1Carbine == nil, "the carbine as it was in the Campaign")
stop()
check(cleared.m1Carbine, "put back at battle_end")
battle(1, 0)
check(M.name() == "classic" and set.m1Carbine == nil, "Classic: as it was")
stop()
battle(1, 8)
check(M.name() == "trench", "Trench mode")
check(set.m1Carbine and set.m1Carbine.suppressed == true, "quiet in Trench mode")
stop()
check(set.m1Carbine == nil, "and as it was after it")
battle(1, 9) check(M.name() == "rush", "rush") stop()
specialEvent = "Aachen"
battle(1, 99) check(M.name() == "event:aachen", "a special event, with its name") stop()
battle(1, 3) check(M.name() == "close_protection", "another Classic mode")
giveTp(1)
check(player.tp == 1, "one point in another Classic mode")
player.mnb2SubGame = 4
giveTp(1)
check(player.tp == 3, "two in Special operation: " .. player.tp)
player.gameType = 0
giveTp(1)
check(player.tp == 4, "one in the Campaign")
done()
"#
    .replace("@FILE@", &file.display().to_string());
    run(&["events_runtime.lua", "where_runtime.lua"], &body);
}

/// QM.Conditions: new conditions in the draw (weights, the game's rules), like through
/// checkBc, side buffs, vehicle swaps while one holds, loot and call-ins at the start,
/// condition_start, and old saves tidied.
/// A condition's game numbers (added once, a flag set, cleared with bcReset), darkness (the
/// night drawn at its strength) and blocks (the game's call-ins, an ability's button and a
/// mod's ordnance refused, the other side's let through).
#[test]
fn condition_keys() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "abilities_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
said = {}
function anounceStuff(t) said[#said + 1] = t end
noAirTxt = "Air asset cancelled due to battle conditions!!"
player = { bc = {}, gameType = 0, landed = 1, skill = {}, deployedTroops = {}, deployedVehicles = {},
  bcModAlliesSpeed = 0, bcModNight = 0, bcModAlliesMoraleBuff = 0 }
function checkBc() return false end
function affectBc() player.bcModAlliesSpeed = player.bcModAlliesSpeed + 5 end
function bcReset() player.bcModAlliesSpeed, player.bcModNight, player.bcModAlliesMoraleBuff = 0, 0, 0 end
function setNewBc() end
fired = {}
function alliedArtyPrefire(x, y) fired[#fired + 1] = "arty" end
function germanArtyPrefire(x, y) fired[#fired + 1] = "german arty" end
function alliedCargoDrop(x) fired[#fired + 1] = "drop" end
function performPlayerSkill5(slot) fired[#fired + 1] = "mortars" end
function performPlayerSkill4(slot) fired[#fired + 1] = "sherman" end
function playerSkillClick(nbr) _G["performPlayerSkill" .. player.skill[nbr].id](nbr) end
--RUNTIMES--
local C = QM.Conditions
local G = QM.Ordnance
local n = C.define("t:roe", { title = "RULES OF ENGAGEMENT", bc_mods = { allies_speed = 10, night = 1, allies_morale_buff = 4, trust = 1 },
  darkness = 0.4, blocks = { "artillery", "airstrike" } })
local m = C.define("t:netting", { title = "STREET NETTING", blocks = { axis = { "artillery" }, both = { "supply" } } })
player.bc = { { id = n }, { id = 2 }, { id = 3 } }

-- Numbers: added on top of the game's once, however often it holds again.
affectBc()
check(player.bcModAlliesSpeed == 15 and player.bcModNight == 1 and player.bcModAlliesMoraleBuff == 4,
  "added to the game's: " .. player.bcModAlliesSpeed .. " " .. player.bcModNight .. " " .. player.bcModAlliesMoraleBuff)
check(player.bcModtrust == nil, "a name the game never reads is left out")
player.bcModAlliesMoraleBuff = 0   -- the game uses it up as the battle starts
C.hold()
C.hold()
check(player.bcModAlliesSpeed == 15 and player.bcModAlliesMoraleBuff == 0 and player.bcModNight == 1, "once: " .. player.bcModAlliesSpeed)
bcReset()
check(player.qmBcAdded == nil and player.bcModAlliesSpeed == 0, "bcReset clears them")
affectBc()
check(player.bcModAlliesSpeed == 15, "and the next battle adds them again: " .. player.bcModAlliesSpeed)

-- Darkness: the night drawn at the condition's strength.
check(__qm_night(false) == true and math.abs(__qm_night_strength() - 0.4) < 1e-9, "darkness 0.4")
player.bc = { { id = 2 }, { id = 3 }, { id = 4 } }
bcReset()
C.hold()
check(__qm_night(false) == false and __qm_night(true) == true and __qm_night_strength() == 1, "no condition: the game's night as it was")
player.bc = { { id = n }, { id = 2 }, { id = 3 } }
C.hold()

-- Blocks: the game's call-ins, the ability button, a mod's ordnance.
check(C.refuses("artillery") and not C.refuses("artillery", "axis") and not C.refuses("supply"), "the Allies' artillery only")
alliedArtyPrefire(1, 2)
germanArtyPrefire(1, 2)
check(#fired == 1 and fired[1] == "german arty" and said[1] and said[1]:find("Artillery cancelled"), "the Allied barrage refused, told")
player.skill = { { id = 5, timer = 0 }, { id = 4, timer = 0 } }
playerSkillClick(1)
playerSkillClick(2)
check(fired[2] == "sherman" and #fired == 2, "the mortars button refused, the Sherman's not")
local barrage = G.register({ id = "t:corps", kind = "artillery" })
check(G.callIn(barrage, 10, 10) == false, "a mod's artillery refused")
local drop = G.register({ id = "t:crate", kind = "drop" })
player.bc = { { id = n }, { id = m }, { id = 3 } }
C.hold()
check(C.refuses("supply") and C.refuses("artillery", "axis") and C.refuses("supply", "axis"), "both sides")
alliedCargoDrop(5)
germanArtyPrefire(1, 2)
check(#fired == 2, "a supply drop and the German barrage refused")
player.gameType = 1
check(not C.refuses("artillery"), "no conditions outside a Campaign battle")
done()
"#,
    );
}

#[test]
fn conditions() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "buffs_runtime.lua",
            "vehicles_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
local seq = {}
love = { math = { random = function() return table.remove(seq, 1) or 0.5 end } }
function buffer() end
function buffUpdate() end
function distanceCheck() return 0 end
cond1 = { "c1" }
mud = { "mud" }
function standarize() end
function spawnSherman() end
player = { bc = {}, gameType = 0, gainz = 3, dayz = 1, endLine = 3000, lootables = {}, deployedTroops = {}, deployedVehicles = {} }
function checkBc(n) for i = 1, 3 do if player.bc[i].id == n then return true end end return false end
function checkViolence() return false end
affected = {}
function affectBc() affected.rain = checkBc(4) end
function bcReset() end
function setNewBc() for i = 1, 3 do player.bc[i] = { id = i + 1 } end end
function createLootByName(name, x, y) player.lootables[#player.lootables + 1] = { name = name, x = x, y = y, life = 60 } end
--RUNTIMES--
local C = QM.Conditions
local G = QM.Ordnance
local barrage = G.register({ id = "t:corps", kind = "artillery" })
calls = 0
G.callIn = function(g, x, y) calls = calls + 1 return true end
QM.Buffs.define("t:mud", { move_bonus = -20 })
local started = {}
QM.Events.on("condition_start", function(id) started[#started + 1] = id end)

local n = C.define("t:rasputitsa", { title = "RASPUTITSA", text = "Mud.", icon = "mud", like = { "rainy_day" },
  buffs = { both = "t:mud" }, vehicle_swap = { sherman = "none" },
  loot = { { item = "loot_panzerFaust", count = 2, at = "start" } }, ordnance = { { id = "t:corps", count = 3 } } })
check(n >= 100000, "a number of its own")
check(_G["conditionTitle_" .. n] == "RASPUTITSA" and _G["cond" .. n] == mud, "shown where the game looks")
-- get: a copy of the keys as they stand.
C.change("link_up", { where = { sectors = { [3] = 8, [4] = 1 }, __qm = { stale = true } } })
local got = C.get("link_up")
check(got and got.id == "link_up" and got.where.sectors[3] == 8, "get a changed game condition")
check(got.where.__qm == nil, "without QM.Where's compiled form, so a changed copy is read afresh")
got.where.sectors[3] = 16
check(C.get("link_up").where.sectors[3] == 8, "a copy")
C.change("link_up", { where = got.where })
check(C.get(C.number("link_up")).where.sectors[3] == 16, "changed back in, by number")
check(C.get("t:rasputitsa").title == "RASPUTITSA" and C.get(n).number == n, "a mod's own")
check(C.get("rainy_day").id == "rainy_day" and C.get("nope") == nil, "an unchanged one, an unknown one")

-- The draw: only the new one and two game ones, by weight.
for i = 1, 74 do C.change(i, { remove = true }) end
C.change("barrage", { remove = false, weight = 1 })
C.change("violence_of_action", { remove = false, weight = 1 })
seq = { 0.1, 0.1, 0.9 }
setNewBc()
local ids = { player.bc[1].id, player.bc[2].id, player.bc[3].id }
check(ids[1] == 1 and ids[2] == 6 and ids[3] == n, "drawn: " .. table.concat(ids, " "))
player.gainz = 1
C.change("warm_meal", { remove = false, weight = 1 })
seq = { 0.1, 0.1, 0.1 }
setNewBc()
check(player.bc[1].id == 10, "no Violence of Action on the beach: " .. player.bc[1].id)
-- ... which stays out when Warm Meal is removed, or has a weight of 0: fewer are drawn, and an
-- empty card stands for each that is missing, never a removed condition.
for _, keys in ipairs({ { remove = true, weight = 1 }, { remove = false, weight = 0 } }) do
  C.change("warm_meal", keys)
  setNewBc()
  local d = C.drawn()
  check(#d == 2 and not C.holds("warm_meal") and not C.holds("violence_of_action"), "no Warm Meal: " .. #d)
  check(player.bc[3].id == C.NONE and _G["cond" .. C.NONE] and _G["conditionTitle_" .. C.NONE] == "", "an empty card")
end
-- Tip of the Spear and Rear Echelon become each other: the one taken out never comes.
C.change("tip_of_the_spear", { remove = false, weight = 1 })
setNewBc()
check(C.holds("tip_of_the_spear"), "ahead")
player.dayz = 5
setNewBc()
check(not C.holds("tip_of_the_spear") and not C.holds("rear_echellon"), "behind, and Rear Echelon is out")
C.change("rear_echellon", { remove = false, weight = 1 })
setNewBc()
check(C.holds("rear_echellon"), "behind")
player.dayz = 1
C.change("tip_of_the_spear", { remove = true })
C.change("rear_echellon", { remove = true })
player.gainz = 3
player.bc = { { id = n }, { id = 1 }, { id = 6 } }

-- like: the game's rain through checkBc; swaps while it holds.
affectBc()
check(affected.rain == true and checkBc(4) == true and checkBc(5) == false, "like")
check(QM.Vehicles.swaps.sherman and QM.Vehicles.swaps.sherman.none == 1, "swap held")
bcReset()
check(QM.Vehicles.swaps.sherman == nil, "and let go")

-- Buffs for both sides.
local d = { faction = "axis", buff = {} }
QM.Buffs.hold(d)
check(#d.buff == 1 and d.buff[1].moveBonus == -20, "side buff")

-- The battle starts: loot that lasts, call-ins, events.
QM.Events.emit("battle_start")
check(#player.lootables == 2 and player.lootables[1].name == "loot_panzerFaust" and player.lootables[1].life == 999, "loot")
check(calls == 3, "call-ins: " .. calls)
check(started[1] == "t:rasputitsa" and started[2] == "violence_of_action", "condition_start: " .. tostring(started[1]))
check(C.holds("t:rasputitsa") and C.holds(1) and not C.holds("rainy_day"), "holds")
-- A mission retried after a retreat keeps its conditions: no second lot of loot; a new draw lays it.
QM.Events.emit("battle_end")
QM.Events.emit("battle_start")
check(#player.lootables == 2, "loot once for a draw: " .. #player.lootables)
bcReset()
QM.Events.emit("battle_start")
check(#player.lootables == 4, "loot again after a new draw: " .. #player.lootables)

-- A save with a condition whose mod is gone.
C.change(1, { remove = true })
player.bc = { { id = 123456 }, { id = 2 }, { id = 3 } }
C.tidy()
check(player.bc[1].id == C.NONE, "only a removed one could take its place: " .. player.bc[1].id)
C.change(1, { remove = false, weight = 1 })
player.bc = { { id = 123456 }, { id = 2 }, { id = 3 } }
C.tidy()
check(player.bc[1].id == 1, "tidied: " .. player.bc[1].id)

-- A card's file is shown at the size of the game's card in its place, the first one's for a new
-- number; a card that names an image keeps its size.
local inherited = {}
__qm_sprite_inherit = function(old, new, name) inherited[name] = { old, new } end
local sand = { "sand" }
C.change(2, { icon_image = sand })
local smoke = C.define("t:smoke", { title = "SMOKE", icon_image = { "smoke" } })
C.apply()
check(inherited.cond2 and inherited.cond2[2] == sand and cond2 == sand, "a game condition's card file")
check(inherited["cond" .. smoke] and inherited["cond" .. smoke][1] == cond1, "a new condition's card file")
check(inherited["cond" .. n] == nil, "a named card keeps its size")
done()
"#,
    );
}

/// A mod's condition in a Classic or Mazocore save (the game draws for every new profile) holds
/// nothing there: no buff, vehicle swap, image or like.
#[test]
fn conditions_hold_only_in_a_campaign() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "images_runtime.lua",
            "buffs_runtime.lua",
            "vehicles_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end } }
function buffer() end
function buffUpdate() end
function distanceCheck() return 0 end
function standarize() end
function spawnTiger() end
cloud1 = { "c1" }
player = { bc = {}, deployedTroops = {}, deployedVehicles = {}, lootables = {} }
function checkBc(n) for i = 1, 3 do if player.bc[i].id == n then return true end end return false end
function affectBc() end
function bcReset() end
function setNewBc() end
--RUNTIMES--
local C = QM.Conditions
local smoke = { "smoke" }
QM.Buffs.define("t:mud", { move_bonus = -20 })
local n = C.define("t:mud", { title = "MUD", like = { "cold_day" }, buffs = { allied = "t:mud" },
  vehicle_swap = { tiger = "none" }, sprites = { cloud1 = { image = smoke, scale = 1 } } })
C.change("highground", { buffs = { allied = "t:mud" }, vehicle_swap = { tiger = "none" } })
local function saved(fields, id)
  fields.bc = { { id = id }, { id = 5 }, { id = 6 } }
  fields.gameState, fields.deployedTroops, fields.deployedVehicles, fields.lootables = 1, {}, {}, {}
  player = fields
  QM.Events.emit("game_loaded")
  QM.Events.emit("battle_start")
  local d = { faction = "allied", buff = {} }
  QM.Buffs.hold(d)
  return #d.buff
end
check(saved({ gameType = 0 }, n) == 1, "Campaign: the buff")
check(QM.Vehicles.swaps.tiger ~= nil, "Campaign: the swap")
check(cloud1 == smoke, "Campaign: the image")
check(checkBc(12) == true, "Campaign: like")
for name, fields in pairs({ Classic = { gameType = 1 }, Mazocore = { gameType = 0, mazocore = {} } }) do
  for _, id in ipairs({ n, C.number("highground") }) do
    local what = name .. ", condition " .. id .. ": "
    check(saved(fields, id) == 0, what .. "no buff")
    check(QM.Vehicles.swaps.tiger == nil, what .. "no swap")
    check(cloud1[1] == "c1", what .. "no image")
    check(checkBc(12) == false, what .. "no like")
  end
end
done()
"#,
    );
}

/// condition_start and map_built reach a mod that only listens: no condition and no [campaign].
#[test]
fn condition_start_and_map_built_for_listeners() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "conditions_runtime.lua",
            "campaign_runtime.lua",
        ],
        r#"
love = {}
cond1 = { "c1" }
player = { gameState = 1, gameType = 0, gainz = 3, bc = { { id = 4 }, { id = 5 }, { id = 6 } } }
local built = 0
function generateBiome() built = built + 1 return "field" end
function setNewBc() end
local game_draw, game_build = setNewBc, generateBiome
--RUNTIMES--
local E, seen = QM.Events, {}
check(generateBiome == game_build, "nothing wrapped while nobody listens")
player.bc[2].id = QM.Conditions.NONE
QM.Conditions.tidy()
check(player.bc[2].id < 75, "an empty card of a mod that is gone is drawn again")
player.bc[2].id = 5
E.on("condition_start", function(id, n) seen[#seen + 1] = id .. ":" .. n end)
E.on("map_built", function(map, step) seen[#seen + 1] = "map " .. tostring(map) .. "@" .. step end)
check(generateBiome() == "field" and built == 1, "the game's map, built once")
player.gameState = 0
E.tick()
check(table.concat(seen, " ") == "map nil@3 rainy_day:4 open_warfare:5 barrage:6", table.concat(seen, " "))
check(setNewBc == game_draw and player.qmLootLaid == nil, "the game's draw is left alone")
seen = {}
player.gameState = 1 E.tick()
player.gameType, player.gameState = 1, 0
generateBiome() E.tick()
check(#seen == 0, "the Campaign's events only")
done()
"#,
    );
}

/// Repeating call-ins: every, first and times on a condition's ordnance, stopped by bcReset and
/// the battle's end; the squad and line places; the Axis's call-ins fly the game's Stuka and Ju 52
/// and mark their explosions as the Axis's.
#[test]
fn condition_call_ins() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "buffs_runtime.lua",
            "vehicles_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end } }
function buffer() end
function buffUpdate() end
function distanceCheck() return 0 end
mud = { "mud" }
function standarize() end
function delayUpdate() end
function alliedFrontLine() return 900 end
played = {}
local function snd(name)
  _G[name] = { clone = function()
    return { play = function() played[#played + 1] = name end, setPitch = function() end, setVolume = function() end }
  end }
end
for _, n in ipairs({ "stukaSound", "planeWarn1", "alliedPlane1", "farShot1", "incoming1" }) do snd(n) end
function addPlane(part, kind) part.kind = kind end
player = { bc = {}, gameType = 0, gainz = 3, dayz = 1, endLine = 3000, lootables = {}, planes = {}, explosions = {},
  topParticles = {}, deployedVehicles = {},
  deployedTroops = { { faction = "allied", x = 400, y = 300, health = 100 }, { faction = "axis", x = 2000, y = 500, health = 100 } } }
function createExplosion(kind, x, y, dad) player.explosions[#player.explosions + 1] = { kind = kind, x = x, y = y } end
function checkBc(n) for i = 1, 3 do if player.bc[i].id == n then return true end end return false end
function checkViolence() return false end
function affectBc() end
function bcReset() end
function setNewBc() end
--RUNTIMES--
local C = QM.Conditions
local G = QM.Ordnance
G.register({ id = "t:mortars", kind = "artillery", shots = 1, delay = 0, interval = 1 })
G.register({ id = "t:stuka", kind = "airstrike", shots = 1, delay = 0 })
local fired = {}
QM.Events.on("ordnance_fired", function(id, dude, side) fired[#fired + 1] = id .. ":" .. tostring(side) end)

-- Places: squad is around a soldier of the other side; line is at the front line.
local x, y = C.place("squad", "axis")
check(x >= 320 and x <= 480 and y >= 220 and y <= 380, "axis fire on the Allies' squad: " .. x .. "," .. y)
x, y = C.place("squad")
check(x >= 1920 and x <= 2080, "allied fire on the Axis's squad: " .. x)
x = C.place("line")
check(x >= 850 and x <= 950, "line: " .. x)
-- Every place keeps y on the 720-high map, at the top of each roll and next to a soldier at its edge.
local roll = randNbr
randNbr = function(n) return n end
player.deployedTroops[1].y = 715
for _, at in ipairs({ "squad", "line", "front", "enemy", "anywhere", "rear" }) do
  local _, py = C.place(at, "axis")
  check(py >= 50 and py <= 700, at .. " stays on the map: " .. py)
end
randNbr = roll
player.deployedTroops[1].y = 300

local n = C.define("t:shelled", { title = "SHELLED", text = "Mortars.", icon = "mud",
  ordnance = { { id = "t:mortars", every = 10, first = 2, times = 3, by = "axis", at = "squad" } } })
local m = C.define("t:watched", { title = "WATCHED", text = "Stukas.", icon = "mud",
  ordnance = { { id = "t:stuka", every = { 20, 40 } , by = "axis" } } })
player.bc = { { id = n }, { id = m }, { id = 1 } }
QM.Events.emit("battle_start")
local function tick(s) for _ = 1, s do delayUpdate(1) end end
check(#fired == 0, "nothing before first")
tick(2)
check(fired[1] == "t:mortars:axis", "first at 2 s: " .. tostring(fired[1]))
tick(10)
check(#fired == 2, "every 10 s: " .. #fired)
-- 0.5 of 20..40 is 30 s, the Stuka's first wait as there is no first.
tick(18)
check(#fired == 4 and fired[4] == "t:stuka:axis", "the Stuka at 30 s, mortars 3 times: " .. table.concat(fired, " "))
tick(40)
check(#fired == 5, "mortars stop at times, the Stuka goes on: " .. table.concat(fired, " "))
local heard = {}
for _, s in ipairs(played) do heard[s] = true end
check(heard.stukaSound and heard.planeWarn1, "the Stuka's sound and the warning: " .. table.concat(played, " "))
local stuka = false
for _, p in ipairs(player.planes) do if p.kind == "stukaSprite" then stuka = true end end
check(stuka, "the Axis's plane is the Stuka")
for _, s in ipairs(played) do check(s ~= "alliedPlane1", "no Allied plane sound") end
local e = player.explosions[1]
check(e and e.qmOrdnance == "t:mortars" and e.qmSide == "axis", "explosion marked: " .. tostring(e and e.qmSide))

-- The battle ends: nothing more comes.
QM.Events.emit("battle_end")
local before = #fired
tick(120)
check(#fired == before, "stopped at the battle's end: " .. #fired)

-- bcReset stops them too.
player.bc = { { id = m }, { id = 1 }, { id = 2 } }
QM.Events.emit("battle_start")
bcReset()
tick(120)
check(#fired == before, "stopped at bcReset: " .. #fired)

-- An Allied call-in as before.
G.callIn("t:stuka", 100, 100)
tick(3)
check(fired[#fired] == "t:stuka:allied" and player.explosions[#player.explosions].qmSide == "allied", "allied")
done()
"#,
    );
}

/// QM.TP over the game's own giveTp with the cap hook in: the cap before ribbons, ribbons still
/// adding, none in Last stand, no cap in Trench mode, and nil putting the game's 20 back.
#[test]
fn tp_cap() {
    let path = qm_schema::dev_decompile!().join("includes/mnb2.lua");
    let Ok(game) = std::fs::read_to_string(&path) else {
        eprintln!("skipping: decompiled game sources not found");
        return;
    };
    let start = game.find("function giveTp(nbr)").unwrap();
    let end = game[start..].find("function giveGermansTP").unwrap() + start;
    let give = game[start..end].replace("tpMax = 20 ", "tpMax = __qm_tp_cap or 20 ");
    assert!(give.contains("__qm_tp_cap"), "the hook's line");
    let body = r#"
ribs = {}
function hasRib(n) return ribs[n] == true end
function checkRibCondition() end
-- The game's battle records: a gain adds to the TP (and to its records, left out here).
BattleRecords = { gain = function(p, amount) return p.tp + amount end }
player = { tp = 0, tpGiven = 0, tpGivenCheck = 1, sessionTPSpent = 0, mnb2SubGame = 0, gameType = 1 }
--GIVE--
--RUNTIMES--
local T = QM.TP
check(T.give(25) == 20 and T.base() == 20, "the game's cap: 20")
check(T.cap(30) == 30, "a cap of 30")
check(T.give(25) == 30, "TP up to 30")
ribs[82] = true
check(T.give(5) == 33, "a ribbon still adds to it")
check(T.cap(10) == 10 and T.give(0) == 13, "a lower cap cuts TP at the next give")
player.mnb2SubGame = 8
check(T.give(20) == 33, "no cap in Trench mode")
player.mnb2SubGame, player.tp = 6, 0
check(T.give(5) == 0, "none in Last stand")
player.mnb2SubGame = 0
check(T.cap(nil) == 20 and T.give(30) == 23, "nil: the game's 20 back, the ribbon still adding")
check(T.cap(-1) == 20, "a wrong cap is refused")
done()
"#
    .replace("--GIVE--", &give);
    run(&["resources_runtime.lua"], &body);
}

/// QM.Mode by gameType and mnb2SubGame; where blocks by mode everywhere, and their Campaign
/// keys only in the Campaign (or for a step given), or as the caller says outside it.
#[test]
fn mode_where() {
    run(
        &["events_runtime.lua", "where_runtime.lua"],
        r#"
--RUNTIMES--
local M, W = QM.Mode, QM.Where
check(M.name() == nil, "no player: no mode")
player = { gameType = 0, mnb2SubGame = 8, gainz = 30 }
check(M.name() == "campaign", "the Campaign, whatever sub-game was set last")
player.gameType = 1
local names = { [0] = "classic", [2] = "hasty", [3] = "close_protection", [4] = "special_operation",
  [5] = "proper_planning", [6] = "last_stand", [7] = "airborne_challenge", [8] = "trench", [9] = "rush" }
for s, n in pairs(names) do
  player.mnb2SubGame = s
  check(M.name() == n, s .. ": " .. tostring(M.name()))
end
player.mnb2SubGame, specialEvent = 99, "Xmas"
check(M.name() == "event:xmas", "a special event by its name")

-- Modes hold everywhere.
check(W.check({ modes = { "event" } }) == true, "event: any special event")
check(W.check({ modes = { "event:brest" } }) == nil, "another event")
check(W.check({ not_modes = { "event:xmas" } }) == nil, "not_modes")
player.mnb2SubGame = 8
check(W.check({ modes = { "classic", "trench" } }) == true, "listed")
check(W.check({ modes = { "Classic" } }) == nil, "not listed (names lowercased)")
-- Campaign keys outside the Campaign: no, unless the caller says yes; a step given counts.
check(W.check({ sectors = { 3 } }) == nil, "steps and sectors do not hold in Classic")
check(W.check({ sectors = { 3 } }, nil, true) == true, "or are skipped when the caller asks")
check(W.check({ modes = { "classic" }, sectors = { 3 } }, nil, true) == nil, "but the modes still count")
check(W.check({ sectors = { 3 } }, 10) == true and W.check({ sectors = { 3 } }, 50) == nil, "a step given is the Campaign's")
player.gameType = 0
check(W.check({ modes = { "campaign" }, sectors = { 4 } }) == true, "in the Campaign: both")
check(W.check({ modes = { "classic" }, sectors = { 4 } }) == nil, "a Campaign block left out by its modes")
-- Mazocore: game type 0 with its own table, a mode of its own; its steps and sectors are not
-- the Campaign's. While it builds terrain on a scratch profile it is still Mazocore.
player.mazocore = {}
check(M.name() == "mazocore" and not W.campaign(), "Mazocore")
check(W.check({ modes = { "mazocore" } }) == true and W.check({ modes = { "campaign" } }) == nil, "by its name")
check(W.check({ sectors = { 4 } }) == nil, "sectors hold in the Campaign only")
player.mazocore = nil
__qm_in_mazocore = true
check(M.name() == "mazocore", "its terrain, built on a profile with no mazocore table")
__qm_in_mazocore = nil
check(M.name() == "campaign" and W.campaign(), "the Campaign again")
done()
"#,
    );
}

/// QM.Where and the draw: sectors by step, a block's checks, "always" ahead of the rest (three
/// at most), a sector's weight, not_in, and every condition drawn as before outside a Campaign.
#[test]
fn condition_where() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
local seq = {}
love = { math = { random = function() return table.remove(seq, 1) or 0.5 end } }
player = { bc = {}, gameType = 0, gainz = 1, dayz = 0 }
function setNewBc() for i = 1, 3 do player.bc[i] = { id = i } end end
--RUNTIMES--
local W = QM.Where
check(W.sector(1) == 1 and W.sector(4) == 2 and W.sector(5) == 3 and W.sector(62) == 6, "sectors by step")
check(select(2, W.sector(299)) == "heart_of_germany" and select(2, W.sector(300)) == "magdeburg_corridor"
  and select(2, W.sector(320)) == "elbe_river", "the Magdeburg corridor, steps 300 to 319")
local n, name = W.sector(400)
check(n == 20 and name == "berlin", "past the last: " .. tostring(name))
check(W.check({ steps = { 5, 30 } }, 4) == nil and W.check({ steps = { 5, 30 } }, 30) == true, "steps")
check(W.check({ sectors = { 3, "st_lo" } }, 30) == true and W.check({ sectors = { 3, "st_lo" } }, 50) == nil, "a list, by number or name")
check(W.check({ sectors = { ["6"] = "always", brest_fortress = 3.5 } }, 62) == "always", "always")
check(W.check({ sectors = { ["6"] = "always", brest_fortress = 3.5 } }, 90) == 3.5, "a weight there")
check(W.check({ not_in = { "vire" } }, 50) == nil and W.check({ not_in = { "vire" } }, 70) == true, "not_in")
check(W.check(nil) == true, "no block: everywhere")
check(W.check({ sectors = { ["6"] = 0, ["7"] = 2 } }, 62) == nil, "a weight of 0: never there")

local C = QM.Conditions
for i = 1, 74 do C.change(i, { remove = true }) end
C.change("barrage", { remove = false })
C.change("k_rations", { remove = false, where = { not_in = { 1 } } })
local car = C.define("t:car_bombs", { title = "CAR BOMBS", where = { sectors = { [6] = "always" } } })
local night = C.define("t:night", { title = "NIGHT", weight = 0.001, where = { sectors = { ["8"] = 1000 } } })
local function drawn()
  local out = {}
  for i = 1, 3 do out[#out + 1] = player.bc[i].id end
  return out
end
local function has(list, x) for _, v in ipairs(list) do if v == x then return true end end return false end

-- Sector 6: CAR BOMBS always, first; the other two by weight.
player.gainz = 63
setNewBc()
local d = drawn()
check(d[1] == car and has(d, 6) and has(d, 11), "always at 6: " .. table.concat(d, " "))
-- Sector 8: NIGHT's weight there wins over its own; CAR BOMBS is never drawn.
player.gainz = 90
for _ = 1, 20 do
  seq = { 0.2, 0.2, 0.2 }
  setNewBc()
  d = drawn()
  check(not has(d, car), "not outside sector 6: " .. table.concat(d, " "))
end
seq = { 0.1, 0.1, 0.1 }
setNewBc()
check(has(drawn(), night), "a sector's weight: " .. table.concat(drawn(), " "))
-- Step 1: K Rations is not_in sector 1, and NIGHT only in 8.
C.change("dug_in", { remove = false })
C.change("cold_day", { remove = false })
player.gainz = 1
setNewBc()
d = drawn()
check(has(d, 6) and has(d, 8) and has(d, 12), "not_in: " .. table.concat(d, " "))

-- Four always in one sector: the first three.
local extra = C.define("t:extra", { title = "EXTRA", where = { sectors = { [6] = "always" } } })
C.change("barrage", { where = { sectors = { operation_luttich = "always" } } })
C.change("k_rations", { where = { sectors = { [6] = "always" } } })
player.gainz = 64
setNewBc()
d = drawn()
check(d[1] == 6 and d[2] == 11 and d[3] == car, "three always, game ones first: " .. table.concat(d, " "))

-- Outside a Campaign, a where block draws as before.
player.gameType = 1
player.gainz = 10
local seen = false
for i = 1, 30 do
  seq = { (i % 10) / 10 + 0.05, 0.5, 0.9 }
  setNewBc()
  if has(drawn(), car) then seen = true end
end
check(seen, "CAR BOMBS drawn outside a Campaign")
done()
"#,
    );
}

/// QM.Conditions sprites: images shown while a condition holds (the later of the three wins
/// one image), sized once like the image they stand in for or as their rule says, put back at
/// bcReset; a changed game condition's swaps, sprites and loot work as a new one's; qm.toml's
/// files become images.
#[test]
fn condition_sprites() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "images_runtime.lua",
            "vehicles_runtime.lua",
            "conditions_runtime.lua",
            "faction_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end },
  filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end },
  graphics = { newImage = function(fd) return { file = fd.name } end } }
function standarize() end
cloud1, cloud2, mist = { "c1" }, { "c2" }, { "m" }
player = { bc = {}, gameType = 0, endLine = 3000, lootables = {}, deployedVehicles = {} }
function checkBc(n) for i = 1, 3 do if player.bc[i].id == n then return true end end return false end
function affectBc() end
function bcReset() end
function setNewBc() end
function createLootByName(name, x, y) player.lootables[#player.lootables + 1] = { name = name, life = 60 } end
--RUNTIMES--
local calls = {}
QM.Sprites = {
  setSize = function(img, w, h) calls[#calls + 1] = "size " .. img[1] .. " " .. w .. "x" .. h end,
  setScale = function(img, k) calls[#calls + 1] = "scale " .. img[1] .. " " .. k end,
  matchSize = function(img, like) calls[#calls + 1] = "match " .. img[1] .. " " .. like[1] end,
  setTransform = function(img, t) calls[#calls + 1] = "place " .. img[1] .. " " .. tostring(t.rotate) end,
}
local smoke, smoke2, dark = { "smoke" }, { "smoke2" }, { "dark" }
local C = QM.Conditions
local a = C.define("t:oil_fires", { title = "OIL FIRES", sprites = { cloud1 = { image = smoke }, mist = dark } })
local b = C.define("t:sandstorm", { title = "SANDSTORM", sprites = { cloud1 = { image = smoke2, scale = 2, rotate = 90 } } })
C.change("heavy_clouds", { vehicle_swap = { sherman = "none" }, sprites = { cloud2 = { image = dark, like = "cloud1" } },
  loot = { { item = "loot_beer", count = 1 } } })

player.bc = { { id = a }, { id = b }, { id = 13 } }
affectBc()
check(cloud1 == smoke2, "the later condition wins one image")
check(mist == dark and cloud2 == dark, "each its images")
check(QM.Vehicles.swaps.sherman and QM.Vehicles.swaps.sherman.none == 1, "a game condition's swap holds")
local got = table.concat(calls, ", ")
check(got:find("match smoke c1", 1, true) and got:find("scale smoke2 2", 1, true) and got:find("place smoke2 90", 1, true), got)
check(got:find("match dark m", 1, true), "sized like the image it stands in for: " .. got)
check(not got:find("match dark c2", 1, true), "an image is sized once: " .. got)
local n = #calls
affectBc()
check(#calls == n and cloud1 == smoke2, "again: sized once, still held")

bcReset()
check(cloud1[1] == "c1" and cloud2[1] == "c2" and mist[1] == "m", "put back at bcReset")
check(QM.Vehicles.swaps.sherman == nil, "the swap let go")

-- A save loaded: its conditions hold without a draw (the game doesn't call affectBc).
player.bc = { { id = b }, { id = 2 }, { id = 3 } }
QM.Events.emit("game_loaded")
check(cloud1 == smoke2 and mist[1] == "m", "a loaded save's images")
player.bc = { { id = 1 }, { id = 2 }, { id = 3 } }
QM.Events.emit("game_loaded")
check(cloud1[1] == "c1", "another save's go back")
player.bc = { { id = a }, { id = b }, { id = 13 } }

-- The battle starts: they hold, and a changed game condition's loot.
QM.Events.emit("battle_start")
check(cloud1 == smoke2 and QM.Vehicles.swaps.sherman, "held at the start")
check(#player.lootables == 1 and player.lootables[1].name == "loot_beer", "a game condition's loot: " .. #player.lootables)

-- qm.toml: files by full path (the loader's), made images.
local path = os.tmpname()
local f = io.open(path, "wb") f:write("png") f:close()
C.load("m", { night = { title = "NIGHT", sprites = { cloud1 = path, mist = { file = path, size = { 10, 20 } }, cloud2 = path .. ".gone" } } })
local d = C.defs["m:night"]
check(d.sprites.cloud1.image and d.sprites.cloud1.image.file and d.sprites.mist.size[2] == 20, "made images")
check(d.sprites.cloud2 == nil, "a file that can't be read is left out")

-- A faction's: files of the faction, their rule kept.
local dir, file = path:match("^(.*)[/\\]([^/\\]+)$")
local R = __qm_factions_runtime
R.load_conditions({ id = "red", replaces = "allied", root = dir,
  conditions = { night = { title = "NIGHT", sprites = { cloud1 = { file = file, rotate = 45 } } } } })
local r = C.defs["red:night"]
check(r and r.sprites.cloud1.image and r.sprites.cloud1.image.file == file and r.sprites.cloud1.rotate == 45
  and r.sprites.cloud1.file == nil, "a faction's condition images")
-- A faction's objective target: its image the faction's file, named for saves.
R.load_conditions({ id = "red", replaces = "allied", root = dir,
  conditions = { raid = { title = "RAID", objective = { kind = "destroy", target = { object = "car", image = file } } },
    run = { title = "RUN", objective = { kind = "reach", target = { 100, 200 } } } } })
local o = C.defs["red:raid"].objective
check(o.kind == "destroy" and o.target.image and o.target.image.file == file and o.target.image_key == "red:" .. file, "a faction's target image")
check(C.defs["red:run"].objective.target[2] == 200, "a spot stays a spot")
os.remove(path)
done()
"#,
    );
}

/// Campaign length: the war's end and the day it is lost on, the last source's; the step of the
/// game's Campaign each step stands for (both ends fixed, evenly between, nothing outside the
/// Campaign or at the game's length); sectors and the top bar's count by it.
#[test]
fn campaign_length() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "data_runtime.lua",
            "campaign_runtime.lua",
        ],
        r#"
function generateBiome() end
function progressTell() return "game" end
player = { gameType = 0, gainz = 1, dayz = 1, shuffleMaps = 0 }
--RUNTIMES--
local M, W = QM.Campaign, QM.Where
check(M.length() == 333 and M.days() == 333 and __qm_campaign_length() == 333, "the game's war")
player.gainz = 120
check(__qm_vstep() == 120 and M.vanillaStep(7) == 7, "at the game's length, the step itself")
check(progressTell() == "game", "the game's count at its length")

M.add("faction", { length = 300 }, true)
M.add("m", { length = 200, maps = {} }, false)
check(M.length() == 200 and M.days() == 200, "the last source's length; days follow it")
M.add("n", { days = 250 }, false)
check(M.length() == 200 and M.days() == 250 and __qm_campaign_days() == 250, "days of their own")

check(M.vanillaStep(1) == 1 and M.vanillaStep(200) == 333, "both ends: " .. M.vanillaStep(200))
check(M.vanillaStep(100) == 166, "evenly between: " .. M.vanillaStep(100))
check(M.vanillaStep(201) == 334, "past the end, one for one")
local last = 0
for s = 1, 200 do
  local v = M.vanillaStep(s)
  check(v > last, "the steps keep their order at " .. s)
  check(M.vanillaStep(M.stepOf(v)) == v and M.stepOf(v) == s, "stepOf finds " .. s)
  last = v
end
-- The ribbon for the Elbe (steps 330 to 332) still comes before the war is won.
check(M.vanillaStep(199) >= 330 and M.vanillaStep(199) < 333, "the Elbe's step: " .. M.vanillaStep(199))
player.gainz = 100
check(__qm_vstep() == 166 and __qm_vstep(player.gainz) == 166, "the step now")
check(W.sector() == 12 and W.sector(1) == 1 and W.sector(200) == 20, "sectors by the game's step: " .. W.sector())
-- The top bar: through the Rhine (163 to 184) in this Campaign's steps.
local first, after = M.stepOf(163), M.stepOf(185)
check(progressTell() == (100 - first) .. "/" .. (after - first), "the top bar's count: " .. progressTell())
player.gainz = 1
check(progressTell() == "1/1", "the beach")

-- Classic keeps its own count.
player.gameType, player.gainz = 1, 8
check(__qm_vstep() == 8 and progressTell() == "game", "Classic's steps untouched")
check(M.stepOf(30) == 30 and __qm_step_check(8, "==", 8) and __qm_ribbon_step(4, 7) == false,
  "Classic's exact checks and ribbon windows untouched")

-- The game's checks on this Campaign's scale: thresholds by the step it stands for, exact ones
-- at the first step that stands for the number.
player.gameType = 0
check(__qm_step_check(100, ">=", 166) and not __qm_step_check(100, ">", 166), "a threshold")
check(__qm_step_check(1, "==", 1) and __qm_step_check(2, "==", 2) and not __qm_step_check(3, "==", 2),
  "leaving the beach, once")
check(__qm_step_check(5, "~=", 2), "~=")

-- The sector ribbons (postMissionAdmin's chain: the first window that holds and isn't held).
local windows = { {2, 3}, {4, 7}, {25, 27}, {47, 50}, {62, 64}, {68, 70}, {85, 87}, {105, 107}, {108, 111},
  {137, 139}, {163, 165}, {185, 188}, {216, 219}, {232, 235}, {262, 265}, {268, 271}, {330, 333} }
local function play(length, jump)
  M.add("short", { length = length }, false)
  local held, given = {}, 0
  local step = 1
  while step < length do
    step = math.min(length, step + 1)
    player.gainz = step
    for n, w in ipairs(windows) do
      local hit
      if n == 1 then hit = __qm_step_check(step, "==", 2) else hit = __qm_ribbon_step(w[1], w[2]) end
      if hit and not held[n] then held[n] = true given = given + 1 break end
      if hit and n == 1 then break end
    end
    step = step + jump - 1
  end
  return given, held
end
local given, held = play(100, 2)
check(given == #windows and held[1], "a 100-step war, every battle won first time: every sector's ribbon, once: " .. given)
given = play(100, 1)
check(given == #windows, "a 100-step war won a step at a time: all of them: " .. given)
given = play(333, 2)
check(given == #windows, "the game's war: as the game gives them: " .. given)
-- A longer war: no later step reads as the beach.
M.add("short", { length = 1000 }, false)
check(M.vanillaStep(2) == 2 and M.vanillaStep(3) == 2 and M.stepOf(2) == 2, "a longer war off the beach")
-- From Lua: the last one set wins; nil takes it back; the mod's maps stay.
M.add("example_mod", { maps = { { builder = "town" } } }, false)
local ok150 = M.setLength("example_mod", 150)
check(ok150 and M.length() == 150 and M.days() == 250, "setLength; days still another source's: " .. M.days())
check(M.setLength("example_mod", 150, 170) and M.days() == 170, "with days")
check(not M.setLength("example_mod", 1) and M.length() == 150, "a length under 2 refused")
check(M.setLength("example_mod") and M.length() == 1000, "taken back: the table before it")
local maps = 0
for _, s in ipairs(M.sources) do if s.owner == "example_mod" then maps = #s.maps end end
check(maps == 1, "the mod's own [campaign] untouched")
done()
"#,
    );
}

/// Crews: the soldier made last is marked as he leaves his vehicle (an Allied tank's crew as
/// tank_crew), drawn with tank_crew's frames where it has them and the grunt's elsewhere, with
/// his bailout frame for a moment, among tank_crew's variants; the event says who left what.
#[test]
fn crews() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "art_runtime.lua",
            "crews_runtime.lua",
        ],
        r#"
local t = 0
love = { timer = { getTime = function() return t end }, math = { random = function() return 0.5 end } }
grunt_idle, grunt_aim, grunt_dead = { "grunt idle" }, { "grunt aim" }, { "grunt dead" }
crew_idle, crew_bailout = { "crew idle" }, { "crew bailout" }
player = { deployedTroops = {} }
--RUNTIMES--
local C, A = QM.Crews, QM.Art
local seen = {}
QM.Events.on("crew_bailed_out", function(d, v) seen[#seen + 1] = { d, v } end)
local tank = { armor = 3, faction = "allied" }
local g = { tag = "grunt", faction = "allied" }
player.deployedTroops[1] = g
__qm_bail_out(tank)
check(g.qmCrew == 1 and g.qmUnit == "tank_crew" and C.tankCrew(g), "an Allied tank's crew marked")
check(#seen == 0, "the event waits for the game to finish making him")
g.spec = "crew"
C.flush()
check(#seen == 1 and seen[1][1] == g and seen[1][2] == tank and seen[1][1].spec == "crew", "the event, next frame")
__qm_bail_out(tank)
C.flush()
check(#seen == 1, "marked once")
-- No tank_crew art: the grunt's.
check(__qm_art(g, "_idle", true) == grunt_idle, "the grunt's frame without tank_crew art")
tank_crew_idle, tank_crew_bailout, tank_crew_dead = { "tc idle" }, { "tc bailout" }, { "tc dead" }
check(__qm_art(g, "_bailout", true) == tank_crew_bailout and __qm_art(g, "_idle", true) == tank_crew_bailout,
  "climbing out: the bailout frame")
t = C.TIME + 0.1
check(__qm_art(g, "_idle", true) == tank_crew_idle and not C.bailing(g), "then his frame")
check(__qm_art(g, "_aim", true) == grunt_aim, "a frame tank_crew lacks is the grunt's")
check(A.name(g, "_dead") == "tank_crew_dead", "his corpse")

-- A German crewman: marked, no tank_crew; his unit's bailout frame.
local c = { tag = "crew", faction = "axis" }
player.deployedTroops[2] = c
t = 10
__qm_bail_out({ armor = 3, faction = "axis" })
C.flush()
check(c.qmCrew == 1 and c.qmUnit == nil, "an Axis crewman marked, no tank_crew")
check(__qm_art(c, "_idle", true) == crew_bailout, "his unit's bailout frame")
-- A gun's crew with no vehicle at hand, and no bailout frame anywhere: his frame.
local a = { tag = "allied", faction = "allied" }
allied_idle = { "allied idle" }
player.deployedTroops[3] = a
__qm_bail_out()
C.flush()
check(a.qmCrew == 1 and a.qmUnit == nil and __qm_art(a, "_idle", true) == allied_idle, "no bailout frame: his own")
check(#seen == 3 and seen[3][2] == nil, "no vehicle at hand")
-- A plain grunt is drawn as the game's.
local plain = { tag = "grunt", faction = "allied" }
check(__qm_art(plain, "_idle", true) == grunt_idle, "a grunt who never left a tank")

-- tank_crew's variants are drawn on the marked crew, not on other grunts.
local v1 = { "v1 idle" }
A.variant("tank_crew", "burnt", { images = { idle = v1 }, weight = 1 })
local g2 = { tag = "grunt", faction = "allied", qmUnit = "tank_crew" }
check(__qm_art(g2, "_idle", true) == v1, "a tank_crew variant: " .. tostring(g2.qmArt))
check(__qm_art(plain, "_idle", true) == grunt_idle and plain.qmArt == nil, "not on other grunts")
done()
"#,
    );
}

/// Campaign maps: the builder of a step (always, weights, sector weights), Shuffle Maps left to
/// the game, step 1 off the beach (no landing), snow, the map's images under a condition's, a
/// save's images again, the Roer's river by the builder, outside a Campaign nothing, and a
/// faction's maps ahead of the mods'.
#[test]
fn campaign_maps() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "data_runtime.lua",
            "campaign_runtime.lua",
            "faction_runtime.lua",
        ],
        r#"
local roll = 1
function randNbr(n) return math.min(roll, n) end
love = { math = { random = function() return 0.5 end },
  filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end },
  graphics = { newImage = function(fd) return { file = fd.name } end } }
cloud1, cloud2 = { "c1" }, { "c2" }
local built = {}
for _, f in ipairs({ "createBeach", "createSwamp", "createTown", "createRuined", "createForest",
    "createArdenne", "createRoer" }) do
  _G[f] = function() built[#built + 1] = f end
end
-- The game's: the builder by the step, snow on the forest's.
function generateBiome()
  built[#built + 1] = "game"
  player.shuffledMap = player.gainz
  player.snowDay = 1
end
-- The game's start of a fresh field: the squads spawn (the beach's checks), then the map.
local beachAtSpawn
function menu_goButton()
  beachAtSpawn = __qm_beach()
  if player.ui_mapReset == 1 then
    roll = 1000000
    generateBiome()
  end
  player.ui_gameStarted = 1
end
player = { gameType = 0, gainz = 1, shuffleMaps = 0, landed = 0, snowDay = 0 }
--RUNTIMES--
local M, I = QM.Campaign, QM.Images
local seen = {}
QM.Events.on("map_built", function(b, step) seen[#seen + 1] = tostring(b) .. "@" .. step end)
check(__qm_beach(), "the beach before anything loads")
-- A new profile: the game builds the first field as it starts, before anything loads.
function mapReset() generateBiome() end
local affected = 0
function affectMap() affected = affected + 1 end
generateBiome()
check(built[#built] == "game" and player.qmMap == nil, "the game's first field")

local sand, smoke = { "sand" }, { "smoke" }
M.add("m", { snow = false, maps = {
  { where = { steps = { 1, 1 } }, builder = "ruined" },
  { where = { steps = { 25, 47 } }, builder = "town", weight = 3 },
  { where = { steps = { 25, 47 } }, builder = "swamp" },
  { where = { sectors = { ardenne = "always", hurtgen_forest = 2 } }, builder = "town" },
  { where = { sectors = { ardenne = "always" } }, builder = "forest" },
  { where = { sectors = { "ardenne" } }, snow = true, sprites = { cloud1 = "art/sand.png" } },
} }, false, function(file) return file == "art/sand.png" and sand or nil end)
check(generateBiome ~= nil and M.installed, "installed")

-- That field, kept for its battle, is built again by the entry for its step as the battle starts.
player.ui_gameStarted, player.ui_mapReset, player.flanking = 0, 0, 0
menu_goButton()
check(built[#built] == "createRuined" and player.qmMap == "ruined" and affected == 1,
  "the first field built again: " .. tostring(built[#built]))
check(beachAtSpawn == false and player.landed == 1, "no landing on it")
check(M.card == nil, "no opening card without a faction's [intro]")
-- Lost and fought again: QuarterMaster's field is kept. A faction's [intro] opens it.
local n = #built
player.ui_gameStarted = 0
__qm_intro_date, __qm_intro_unit = "October 17, 2016", "Task Force Fury"
menu_goButton()
check(#built == n and affected == 1, "a field of QuarterMaster's is kept")
check(M.card and M.card.date == "October 17, 2016" and M.card.unit == "Task Force Fury", "the opening card")
local now, printed, alpha = 0, {}, nil
love.timer = { getTime = function() return now end }
love.graphics.getColor = function() return 1, 1, 1, 1 end
love.graphics.getFont = function() return nil end
love.graphics.setFont = function() end
love.graphics.setColor = function(r, g, b, a) alpha = a end
love.graphics.rectangle = function() end
love.graphics.printf = function(s) printed[#printed + 1] = s end
__qm_opening()
check(printed[1] == "October 17, 2016" and printed[2] == "Task Force Fury", "the card drawn")
now = M.CARD_HOLD + M.CARD_FADE / 2
printed = {}
__qm_opening()
check(#printed == 2 and alpha == 1, "fading, the colour put back")
now = M.CARD_HOLD + M.CARD_FADE
__qm_opening()
check(M.card == nil, "the card gone after its fade")
__qm_intro_date, __qm_intro_unit = nil, nil
-- A field the game built at a step no entry gives a map: kept, and not asked again.
player.gainz, player.qmMap, player.qmMapStep, player.ui_gameStarted = 3, nil, nil, 0
menu_goButton()
check(#built == n and player.qmMapStep == 3, "no entry at the step: the game's field kept")
player.gainz, player.landed = 1, 0

-- Step 1 on ruined: no landing, the beach's checks off, no snow.
generateBiome()
check(built[#built] == "createRuined" and player.qmMap == "ruined", "step 1: " .. tostring(built[#built]))
check(player.shuffledMap == 48 and player.landed == 1, "the builder's sounds, no landing")
check(not __qm_beach() and player.snowDay == 0, "off the beach, no snow")
check(seen[1] == "nil@1" and seen[2] == "ruined@1", "map_built, the game's own field too: " .. tostring(seen[2]))

-- Weights: 3 to 1.
player.gainz = 30
roll = 1
generateBiome()
check(player.qmMap == "town", "the first roll draws town")
roll = 1000000
generateBiome()
check(player.qmMap == "swamp", "the last roll draws swamp")

-- A fresh field: the map is chosen before the squads spawn, and built as chosen.
player.ui_gameStarted, player.ui_mapReset = 0, 1
player.gainz, player.landed, player.qmMap = 1, 0, "town"
menu_goButton()
check(beachAtSpawn == false and player.qmMap == "ruined" and player.landed == 1, "step 1 chosen before the spawns")
player.gainz, player.ui_gameStarted, roll = 30, 0, 1
menu_goButton()
check(player.qmMap == "town", "built as chosen, whatever the roll as it is built: " .. tostring(player.qmMap))
player.ui_gameStarted, player.ui_mapReset = 1, 0
roll = 1
menu_goButton()
check(player.qmMap == "town", "a battle fought again keeps its map")

-- Always: the last one in the sector; its snow and images from the entry without a builder.
player.gainz = 190
generateBiome()
check(player.qmMap == "forest" and built[#built] == "createForest", "always, the last: " .. tostring(player.qmMap))
check(player.snowDay == 1, "an entry's snow over [campaign]'s")
check(cloud1 == sand, "the map's image")

-- A condition's image over the map's, and the map's again after.
I.hold("conditions", I.LAYERS.conditions, "cloud1", smoke)
check(cloud1 == smoke, "the condition's over the map's")
I.release("conditions")
check(cloud1 == sand, "the map's again")

-- A save: its map's images again.
I.release("maps")
check(cloud1[1] == "c1", "released")
QM.Events.emit("game_loaded")
check(cloud1 == sand, "a save's map images")

-- A sector weight: hurtgen_forest's town at 2 against nothing else.
player.gainz = 140
generateBiome()
check(player.qmMap == "town" and cloud1[1] == "c1", "a sector weight; the images let go")

-- Shuffle Maps: after step 1 the game's map, [campaign] snow still.
player.shuffleMaps = 1
player.gainz = 30
generateBiome()
check(built[#built] == "game" and player.qmMap == nil and player.snowDay == 0, "shuffled: the game's, no snow")
player.gainz = 1
generateBiome()
check(player.qmMap == "ruined", "step 1 is still the mod's with Shuffle Maps on")
player.shuffleMaps = 0

-- Nothing holds: the game's, and the beach at step 1 when nothing says otherwise.
M.sources = {}
player.landed = 0
generateBiome()
check(built[#built] == "game" and player.qmMap == nil and __qm_beach() and player.landed == 0, "the game's beach")
check(player.snowDay == 1, "no [campaign] snow: the game's")

-- The Roer's river goes by the builder.
player.qmMap = "roer"
check(__qm_roer(false) == true, "a roer map has the river")
player.qmMap = "town"
check(__qm_roer(true) == false, "a town map at the Roer's steps has none")
player.qmMap = nil
check(__qm_roer(true) == true, "the game's own")

-- Outside a Campaign: the game's, nothing held.
M.add("m", { snow = false, maps = { { builder = "town" } } }, false, function(img) return img end)
player.gameType = 1
player.snowDay = 1
generateBiome()
check(built[#built] == "game" and player.qmMap == nil and player.snowDay == 1, "outside a Campaign")
check(__qm_roer(true) == true, "the game's river outside a Campaign")
player.gameType = 0

-- qm.toml: files by full path (the loader's), made images; an unknown builder left out.
local path = os.tmpname()
local f = io.open(path, "wb") f:write("png") f:close()
M.load("q", { maps = { { builder = "moon", sprites = { cloud2 = path, cloud1 = path .. ".gone" } } } })
local q = M.sources[#M.sources].maps[1]
check(q.builder == "moon" and q.sprites.cloud2.image.file and q.sprites.cloud1 == nil, "qm.toml's images; a builder kept (it may be a map type)")

-- A faction's: ahead of the mods', its files; an Axis faction's left out.
local dir, file = path:match("^(.*)[/\\]([^/\\]+)$")
local R = __qm_factions_runtime
R.load_campaign({ id = "red", replaces = "allied", root = dir,
  campaign = { maps = { { builder = "ardenne", sprites = { cloud1 = { file = file, scale = 2 } } } } } })
check(M.sources[1].owner == "red" and M.sources[1].maps[1].sprites.cloud1.image.file == file
  and M.sources[1].maps[1].sprites.cloud1.scale == 2, "a faction's maps first")
R.load_campaign({ id = "grey", replaces = "axis", root = dir, campaign = { maps = { { builder = "town" } } } })
check(M.sources[1].owner == "red" and M.sources[#M.sources].owner ~= "grey", "an Axis faction's left out")
player.gainz = 30
roll = 1
generateBiome()
check(player.qmMap == "ardenne", "the faction's first in the draw: " .. tostring(player.qmMap))
roll = 1000000
generateBiome()
check(player.qmMap == "town", "then the mods': " .. tostring(player.qmMap))
check(q.builder == nil, "a builder that is no map type is left out in the draw")
os.remove(path)
done()
"#,
    );
}

/// own_size: each frame of an own-size unit drawn at its file's size, centred in the game
/// frame's box; a frame with its own [sprites] rule left to it; other units as before.
#[test]
fn unit_own_size() {
    run(
        &["faction_runtime.lua"],
        r#"
local sizes = {}
local function image(name)
  local w, h = sizes[name][1], sizes[name][2]
  return { name = name, getWidth = function() return w end, getHeight = function() return h end }
end
love = { filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end },
  graphics = { newImage = function(fd) return image(fd.name:match("([^/\\]+)$")) end } }
--RUNTIMES--
local rules = {}
_G.__qm_sprite_rules = function(id, t) for k, v in pairs(t) do rules[k] = v end end
QM = QM or {}
QM.Sprites = { rawSize = function(img) return img.getWidth(), img.getHeight() end }
local paths = {}
for i = 1, 3 do
  local p = os.tmpname()
  local f = io.open(p, "wb") f:write("png") f:close()
  paths[i] = p
end
local dir = paths[1]:match("^(.*)[/\\][^/\\]+$")
local function base(p) return p:match("([^/\\]+)$") end
sizes[base(paths[1])] = { 51, 94 }
sizes[base(paths[2])] = { 70, 94 }
sizes[base(paths[3])] = { 30, 60 }
sizes.game = { 40, 80 }
allied_bazooka, para_bazooka, allied_idle, sarge_idle = image("game"), image("game"), image("game"), image("game")
local R = __qm_factions_runtime
R.load_frames({ id = "red", replaces = "allied", root = dir,
  frames = { allied = { bazooka = base(paths[1]), idle = base(paths[3]) }, para = { bazooka = base(paths[2]) },
    sarge = { idle = base(paths[3]) } },
  own_size = { "allied_bazooka", "para_bazooka", "allied_idle" },
  sprite_sizes = { allied_idle = { offset = { 0, 2 } } } })
local a, p = rules.allied_bazooka, rules.para_bazooka
check(a and a.draw_size[1] == 51 and a.draw_size[2] == 94 and a.offset[1] == -5.5 and a.offset[2] == -7,
  "allied_bazooka at its own 51x94, centred")
check(p and p.draw_size[1] == 70 and p.draw_size[2] == 94 and p.offset[1] == -15, "para_bazooka at its own 70x94")
check(rules.allied_idle == nil, "a frame with its own rule is left to it")
check(rules.sarge_idle == nil, "a unit without own_size as before")
-- tank_crew, whose frames the game has none of: in the grunt's box.
grunt_bazooka = image("game")
R.load_frames({ id = "crew", replaces = "allied", root = dir,
  frames = { tank_crew = { bazooka = base(paths[1]) } }, own_size = { "tank_crew_bazooka" } })
local c = rules.tank_crew_bazooka
check(c and c.draw_size[1] == 51 and c.offset[1] == -5.5 and c.offset[2] == -7, "tank_crew at its own size, in the grunt's box")
check(allied_bazooka.name == base(paths[1]), "the frame is set")
-- A worn frame: drawn at the size of the game frame it was made for, centred in this unit's.
rules = {}
sizes.axis_game, sizes.ss_game = { 100, 100 }, { 49, 57 }
axis_parry, ss_parry, fj_parry, ss_idle = image("axis_game"), image("ss_game"), image("axis_game"), image("ss_game")
R.load_frames({ id = "isis", replaces = "axis", root = dir,
  frames = { axis = { parry = base(paths[1]) }, ss = { parry = base(paths[1]), idle = base(paths[3]) },
    fj = { parry = base(paths[1]) } },
  worn_from = { ss_parry = "axis_parry", fj_parry = "axis_parry", ss_idle = "axis_idle" },
  sprite_sizes = { ss_idle = { offset = { 0, 2 } } } })
local s = rules.ss_parry
check(s and s.draw_size[1] == 100 and s.draw_size[2] == 100 and s.offset[1] == -25.5 and s.offset[2] == -21.5,
  "ss_parry drawn as axis_parry's 100x100, centred in its 49x57")
check(rules.fj_parry == nil, "a worn frame the same size as its own: no rule")
check(rules.ss_idle == nil, "a worn frame with its own rule is left to it")
check(rules.axis_parry == nil, "a unit's own frame as before")
-- [sprites] variants go to QM.Map, each file the faction's image under its file's name.
local got = {}
QM.Map = { set_variants = function(name, list, w, owner) got[name] = { list = list, w = w, owner = owner } end }
R.load_sprite_variants({ id = "red", root = dir, sprite_variants = {
  car = { weight = 2, list = { { file = base(paths[1]), destroyed = base(paths[2]), weight = 3, where = { steps = { 1, 4 } } } } },
  church = { list = { { floor = base(paths[3]), weight = 1 } } } } })
local v = got.car and got.car.list[1]
check(v and got.car.w == 2 and got.car.owner == "faction:red" and v.image.name == base(paths[1])
  and v.image_key == "red:" .. base(paths[1]) and v.destroyed.name == base(paths[2]) and v.weight == 3
  and v.where.steps[2] == 4 and v.file == nil, "a car's variant")
check(got.church and got.church.list[1].floor.name == base(paths[3]) and got.church.list[1].floor_key == "red:" .. base(paths[3]), "a building's")
-- A unit's variant on the units that wear its art: where the game's frames differ in size, each
-- has an image of its own, drawn as large as the unit's the frame was made for.
rules = {}
local seen = {}
QM.Art = { variant = function(tag, id, keys) seen[tag] = keys end,
  unit_frame = function(tags, frame) return rawget(_G, tags[1] .. frame) end }
sizes.base_game, sizes.para_game = { 53, 63 }, { 62, 67 }
allied_fragThrow1, para_fragThrow1, french_fragThrow1 = image("base_game"), image("para_game"), image("base_game")
R.load_unit_art({ id = "red", root = dir, replaces = "allied", unit_art = { { unit = "base", tags = { "allied", "para", "french" },
  variants = { { id = "snow", frames = { fragThrow1 = base(paths[1]), idle = base(paths[3]) } } } } } })
local own = rules["qmart:red:base:snow:para_fragThrow1"]
check(seen.allied.art == "qmart:red:base:snow" and seen.french.art == seen.allied.art
  and seen.french.images.fragThrow1 == seen.allied.images.fragThrow1, "the same size: the same image")
check(seen.para.art == "qmart:red:base:snow:para" and seen.para.images.fragThrow1 ~= seen.allied.images.fragThrow1
  and seen.para.images.fragThrow1.name == base(paths[1]), "another size: an image of its own")
check(seen.para.images.idle == seen.allied.images.idle, "its other frames are shared")
check(own and own.draw_size[1] == 53 and own.draw_size[2] == 63 and own.offset[1] == 4.5 and own.offset[2] == 2, "drawn as large as the unit's, centred")
for _, p in ipairs(paths) do os.remove(p) end
done()
"#,
    );
}

/// Vehicle variants: drawn by weight at spawn (the vehicle itself by its base weight), the
/// variant's numbers over the tag's, its images as <art><part> (its own or the vehicle's),
/// its wreck and debris renamed, its name, and a save without the variant's mod tidied.
#[test]
fn vehicle_variants() {
    run(
        &["events_runtime.lua", "vehicles_runtime.lua"],
        r#"
function randNbr(n) return 1 end
local seq = {}
love = { math = { random = function() return table.remove(seq, 1) or 0.5 end } }
shermanBody, shermanTurret, shermanDriver, sherman_husk, sherman_debris1, sherman_debris2 = {"b"}, {"t"}, {"d"}, {"h"}, {"d1"}, {"d2"}
opel_debris1 = {"opel 1"}
t34Body, t34Husk, t34Debris = {"T34 body"}, {"T34 husk"}, {"T34 debris"}
local placed = { [shermanBody] = { draw_size = { 320, 320 }, offset = { -35, -35 } } }
QM = { Sprites = {
  scaleOf = function(img) return img.k or 1, img.k or 1 end,
  transformOf = function(img) return placed[img] end,
  matchSize = function(img, like) img.like = like return true end,
  setTransform = function(img, t) placed[img] = t return true end } }
player = { deployedVehicles = {}, deco = {}, particles = {} }
function standarize() end
function spawnSherman()
  local v = { tag = "sherman", faction = "allied", health = 300, maxHealth = 300 }
  player.deployedVehicles[#player.deployedVehicles + 1] = v
  standarize(v)
end
function shermanExplo(veh)
  player.deco[#player.deco + 1] = { name = "sherman_husk" }
  player.particles[#player.particles + 1] = { sprite = "sherman_debris2" }
  player.particles[#player.particles + 1] = { sprite = "smoke1" }
  player.particles[#player.particles + 1] = { sprite = "opel_debris1" }
end
--RUNTIMES--
local V = QM.Vehicles
V.set("sherman", { stats = { health = 250 } })
V.variant("sherman", "t34_76", { weight = 3, name = "T-34/76", images = { Body = t34Body, _husk = "t34Husk" },
  debris = { t34Debris }, stats = { health = 180 } })
V.base("sherman", 1)

seq = { 0.1 }   -- 0.1 * 4 = 0.4 < 1: the Sherman itself
spawnSherman()
local s = player.deployedVehicles[1]
check(s.qmVariant == nil and s.qmArt == nil and s.health == 250, "the base: " .. tostring(s.qmVariant))
seq = { 0.9 }
spawnSherman()
local t = player.deployedVehicles[2]
check(t.qmVariant == "t34_76" and t.qmArt == "qmv_t34_76", "the variant")
check(t.health == 180 and t.maxHealth == 180, "its numbers over the tag's: " .. t.health)
check(qmv_t34_76Body == t34Body and qmv_t34_76Turret == shermanTurret and qmv_t34_76_husk == t34Husk, "its images, the rest the vehicle's")
check(qmv_t34_76_debris1 == t34Debris and qmv_t34_76_debris2 == t34Debris, "debris spread")
check(t34Body.like == shermanBody and placed[t34Body] == placed[shermanBody], "shown as the vehicle's body: its size and place")
check(t34Husk.like == sherman_husk and placed[t34Husk] == nil, "the wreck at the wreck's size")
check(t34Debris.like == sherman_debris1, "debris at the first piece's size")
check(V.label(t) == "T-34/76" and V.label(s) == nil, "label")

shermanExplo(t)
check(player.deco[1].name == "qmv_t34_76_husk" and player.deco[1].qmBase == "sherman_husk", "its wreck")
check(player.particles[1].sprite == "qmv_t34_76_debris2" and player.particles[2].sprite == "smoke1", "its debris")
check(player.particles[3].sprite == "qmdebris:qmv_t34_76:1" and rawget(_G, "qmdebris:qmv_t34_76:1") == t34Debris,
  "its pieces stand in for another vehicle's: " .. tostring(player.particles[3].sprite))
check(t34Debris.like == sherman_debris1, "still at its own first piece's size")
shermanExplo(s)
check(player.deco[2].name == "sherman_husk", "the base's wreck stays")
check(player.particles[6].sprite == "opel_debris1", "the base throws the game's")
local sized = { "sized body", k = 0.5 }
V.variant("sherman", "t34_85", { weight = 0, images = { Body = sized } })
V.build_art(V.byVariant.t34_85)
check(qmv_t34_85Body == sized and sized.like == nil and placed[sized] == nil, "a size of its own is kept")

-- A save made with the variant, loaded without it.
V.byVariant.t34_76 = nil
qmv_t34_76Body, qmv_t34_76_husk = nil, nil
V.tidy()
check(t.qmArt == nil and player.deco[1].name == "sherman_husk", "tidied")
done()
"#,
    );
}

/// A vehicle's own wreck: an image (sized like the game's wreck for it), a file from qm.toml,
/// or an image global; taken even where the game leaves another vehicle's wreck (the m20 the
/// greyHound's, the churchill the sherman's); a variant's own wreck first; one vehicle at a
/// time; the game's wreck for the rest; a save without the mod tidied.
#[test]
fn vehicle_wrecks() {
    run(
        &["events_runtime.lua", "vehicles_runtime.lua"],
        r#"
function randNbr(n) return 1 end
local seq = {}
love = { math = { random = function() return table.remove(seq, 1) or 0.5 end } }
local sized = {}
QM = { Sprites = { matchSize = function(img, box) sized[#sized + 1] = { img, box } return true end },
  Data = { image = function(path) if path == "C:/m/wreck.png" then return { "file wreck" } end end } }
greyHound_husk, m20_husk, sherman_husk, churchill_husk, m20Body = {"gh husk"}, {"m20 husk"}, {"sh husk"}, {"ch husk"}, {"m20 body"}
local mine, late = {"my m20 wreck"}, {"late m20 wreck"}
player = { deployedVehicles = {}, deco = {}, particles = {} }
function standarize() end
local function spawner(tag) return function()
  local v = { tag = tag, faction = "allied" }
  player.deployedVehicles[#player.deployedVehicles + 1] = v
  standarize(v)
  return v
end end
spawnM20, spawnGreyHound, spawnChurchill = spawner("m20"), spawner("greyHound"), spawner("churchill")
local function explo(name) return function(veh) player.deco[#player.deco + 1] = { name = name } end end
m20Explo, greyHoundExplo, churchillExplo = explo("greyHound_husk"), explo("greyHound_husk"), explo("sherman_husk")
--RUNTIMES--
local V = QM.Vehicles
local function last() return player.deco[#player.deco] end

V.set("all", { wreck = mine })
check(V.wrecks.all == nil, "one vehicle at a time")
V.set("m20", { wreck = mine })
check(V.get("m20").wreck == "qmwreck:m20" and rawget(_G, "qmwreck:m20") == mine, "kept as a global")
local m = spawnM20()
m20Explo(m)
check(last().name == "qmwreck:m20" and last().qmBase == "greyHound_husk", "the m20's own wreck: " .. tostring(last().name))
check(#sized == 1 and sized[1][1] == mine and sized[1][2] == m20_husk, "sized like the game's m20 wreck")
m20Explo(spawnM20())
check(#sized == 1, "sized once")
greyHoundExplo(spawnGreyHound())
check(last().name == "greyHound_husk" and last().qmBase == nil, "the greyHound keeps the game's")

-- A variant's own wreck comes first; one without takes the vehicle's.
V.variant("m20", "late", { weight = 1, images = { _husk = late } })
V.variant("m20", "plain", { weight = 1 })
seq = { 0.1 }
local l = spawnM20()
check(l.qmVariant == "late", "the late variant")
m20Explo(l)
check(last().name == "qmv_late_husk" and last().qmBase == "greyHound_husk", "the variant's own wreck: " .. tostring(last().name))
seq = { 0.9 }
local pl = spawnM20()
check(pl.qmVariant == "plain", "the plain variant")
m20Explo(pl)
check(last().name == "qmwreck:m20", "a variant without one: the vehicle's")

-- An image global, and a file from qm.toml.
V.set("churchill", { wreck = "churchill_husk" })
churchillExplo(spawnChurchill())
check(last().name == "churchill_husk" and last().qmBase == "sherman_husk", "by name")
V.load("example_mod", { greyHound = { wreck_file = "C:/m/wreck.png" } })
greyHoundExplo(spawnGreyHound())
check(last().name == "qmwreck:greyHound" and rawget(_G, "qmwreck:greyHound")[1] == "file wreck", "a qm.toml file")
V.load("example_mod", { churchill = { wreck_file = "C:/m/missing.png" } })
churchillExplo(spawnChurchill())
check(last().name == "churchill_husk", "a missing file keeps what was set")

-- A save made with the wreck, loaded without the mod.
_G["qmwreck:m20"] = nil
V.tidy()
check(player.deco[1].name == "greyHound_husk", "tidied")
done()
"#,
    );
}

/// A vehicle's own debris: each piece of another vehicle's its wreck throws (the landMattress
/// throws the m5's and an opel's) is one of its own in turn, sized like the piece it first
/// stands in for; its own pieces stay; one vehicle at a time; an empty list is the game's again.
#[test]
fn vehicle_debris() {
    run(
        &["events_runtime.lua", "vehicles_runtime.lua"],
        r#"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end } }
local sized = {}
QM = { Sprites = { matchSize = function(img, box) sized[#sized + 1] = { img, box } return true end,
  scaleOf = function() return 1, 1 end, transformOf = function() return nil end, setTransform = function() end } }
m5_debris1, m5_debris2, opel_debris1, deuce_debris1 = {"m5 1"}, {"m5 2"}, {"opel 1"}, {"deuce 1"}
player = { deployedVehicles = {}, deco = {}, particles = {} }
function standarize() end
local function spawner(tag) return function()
  local v = { tag = tag, faction = "allied" }
  player.deployedVehicles[#player.deployedVehicles + 1] = v
  standarize(v)
  return v
end end
spawnLandMattress, spawnDeuce, spawnM5 = spawner("landMattress"), spawner("deuce"), spawner("m5")
local function explo(...) local pieces = { ... } return function(veh)
  player.deco[#player.deco + 1] = { name = "m5_husk" }
  for _, s in ipairs(pieces) do player.particles[#player.particles + 1] = { sprite = s } end
end end
landMattressExplo = explo("m5_debris1", "m5_debris2", "opel_debris1")
m5Explo = explo("m5_debris1", "m5_debris2")
deuceExplo = explo("deuce_debris1", "opel_debris1")
--RUNTIMES--
local V = QM.Vehicles
local function sprites(from)
  local out = {}
  for i = from, #player.particles do out[#out + 1] = player.particles[i].sprite end
  return table.concat(out, ",")
end

check(V.set("all", { debris = { "x" } }) and V.debris.all == nil, "one vehicle at a time")
local a, b = {"himars piece a"}, {"himars piece b"}
V.set("landMattress", { debris = { a, b } })
check(V.get("landMattress").debris[1] == "qmdebris:landMattress:1" and rawget(_G, "qmdebris:landMattress:2") == b, "kept as globals")
landMattressExplo(spawnLandMattress())
check(sprites(1) == "qmdebris:landMattress:1,qmdebris:landMattress:2,qmdebris:landMattress:1", "its own pieces in turn: " .. sprites(1))
check(#sized == 2 and sized[1][1] == a and sized[1][2] == m5_debris1 and sized[2][1] == b and sized[2][2] == m5_debris2,
  "each sized like the piece it first stands in for")
local n = #player.particles
m5Explo(spawnM5())
check(sprites(n + 1) == "m5_debris1,m5_debris2", "the m5 keeps the game's")

-- Its own pieces stay its own; another vehicle's take its list, by image name too.
truck_bit = {"truck bit"}
V.set("deuce", { debris = { "truck_bit" } })
n = #player.particles
deuceExplo(spawnDeuce())
check(sprites(n + 1) == "deuce_debris1,truck_bit", "own piece kept, the opel's its own: " .. sprites(n + 1))

-- An empty list: the game's pieces again.
V.set("landMattress", { debris = {} })
n = #player.particles
landMattressExplo(spawnLandMattress())
check(sprites(n + 1) == "m5_debris1,m5_debris2,opel_debris1", "the game's again")
done()
"#,
    );
}

/// QM.Map: an object built as the game builds it (its cover tied by cheeseID, taken with it),
/// through a game builder (everything it put down tagged, cover changed), drawn with its own
/// image while that is loaded and the game's otherwise, its own destroyed image left when the
/// game destroys it (laid for it where the game leaves only flying debris); place lists in a
/// line and scattered, on a condition, an ability's click and [map] (once a battle), and auras.
#[test]
fn placed_objects() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "ordnance_runtime.lua",
            "map_runtime.lua",
            "abilities_runtime.lua",
            "conditions_runtime.lua",
        ],
        r#"
local rolls = 0
function randNbr(n) rolls = rolls + 1 return 1 + rolls % n end
love = { math = { random = function(n) return n and 1 or 0.5 end } }
said = {}
function anounceStuff(t) said[#said + 1] = t end
function alliedFrontLine() return 800 end
car, car_destroyed, sandBags, crate1, crate2_destroyed, hayStack, dirt1, plankPile = {"car"}, {"car wreck"}, {"sandbags"}, {"crate"}, {"debris"}, {"hay"}, {"dirt"}, {"planks"}
player = { gameState = 1, landed = 1, gameType = 0, gainz = 3, endLine = 3000, screenx = 0, screeny = 0, skill = {}, bc = {},
  placeables = {}, deco = {}, buildings = {}, rocks = {}, groundType = {}, deployedTroops = {}, deployedVehicles = {}, lootables = {} }
deleted = {}
function deleteRelatedCover(id)
  deleted[#deleted + 1] = id
  for i = #player.groundType, 1, -1 do if player.groundType[i].cheeseID == id then table.remove(player.groundType, i) end end
end
function mapSanity(s) return s.x > 300 end
-- The game's builder: a placeable, dirt decos, two cover boxes.
function createSandBagWall2(x, y)
  local id = randNbr(9999999999)
  player.placeables[#player.placeables + 1] = { name = "sandBags", x = x, y = y, size = 14, rotation = 0, cheeseID = id }
  player.deco[#player.deco + 1] = { name = "dirt1", x = x, y = y, size = 2 }
  player.groundType[#player.groundType + 1] = { x = x - 40, y = y - 60, width = 30, length = 120, cover = 51, midpoint = x, cheeseID = id }
  player.groundType[#player.groundType + 1] = { x = x + 10, y = y - 60, width = 30, length = 120, cover = 51, midpoint = x, cheeseID = id }
end
-- The game's destruction, as far as these checks need it: a car leaves its wreck, a plank pile
-- only flying planks.
function destruction(x, y, radius)
  for i = #player.placeables, 1, -1 do
    local p = player.placeables[i]
    local dx, dy = p.x - x, p.y - y
    if dx * dx + dy * dy < radius * radius and (p.name == "car" or p.name == "plankPile") then
      if p.name == "car" then player.deco[#player.deco + 1] = { name = "car_destroyed", x = p.x, y = p.y, size = 10, rotation = 0 } end
      deleteRelatedCover(p.cheeseID)
      table.remove(player.placeables, i)
    end
  end
end
function checkBc(n) for i = 1, 3 do if player.bc[i] and player.bc[i].id == n then return true end end return false end
function checkViolence() return false end
function affectBc() end
function bcReset() end
function setNewBc() end
local held = {}
QM = { Buffs = { placed_auras_used = function() held.placed = true end, objects_changed = function() held.changed = (held.changed or 0) + 1 end, define = function(name, t) QM.Buffs.defined = name end },
  Sprites = { matchSize = function(img, base) img.like = base end },
  Data = { image = function(path) if path == "C:/m/logs.png" then return { "file logs" } end end } }
--RUNTIMES--
local M = QM.Map
local E = QM.Events
player.gameState = 0
E.tick()

-- A car as the game builds one: its cover either side, tied by cheeseID.
local c = M.place("car", 1000, 400)
check(c and c.name == "car" and c.size == 9.5 and c.qmObject == "car" and c.qmPlaced == true, "a car")
check(#player.groundType == 2, "two cover boxes: " .. #player.groundType)
local g1, g2 = player.groundType[1], player.groundType[2]
check(g1.cheeseID == c.cheeseID and g1.cover == 50 and g1.x == 940 and g1.width == 30 and g1.length == 110 and g1.y == 345 and g1.midpoint == 1000, "left box")
check(g2.x == 1030 and g2.cover == 50, "right box")
check(M.img(c) == car, "drawn as the game's car")

-- The game destroys it: its cover goes, its wreck stays.
destruction(1000, 400, 50)
check(#player.placeables == 0 and #player.groundType == 0 and player.deco[1].name == "car_destroyed", "destroyed by the game")
check(player.deco[1].qmArt == nil, "the game's wreck")

-- With images of its own: drawn with them, its own wreck, the game's without the mod.
local mine, wreck = { "my car" }, { "my wreck" }
local o = M.place("car", 2000, 400, { image = mine, image_key = "t:car", destroyed = wreck, destroyed_key = "t:wreck", cover = 70 })
check(o.name == "car" and o.qmArt == "qmmap:t:car" and rawget(_G, "qmmap:t:car") == mine, "kept as a global, the game's name in the save")
check(mine.like == car and wreck.like == car_destroyed, "sized like the game's car and wreck")
check(player.groundType[1].cover == 70, "cover 70")
check(M.img(o) == mine, "drawn with its own")
rawset(_G, "qmmap:t:car", nil)
check(M.img(o) == car, "without the mod: the game's car")
rawset(_G, "qmmap:t:car", mine)
destruction(2000, 400, 50)
local d = player.deco[#player.deco]
check(d.name == "car_destroyed" and d.qmArt == "qmmap:t:wreck" and M.img(d) == wreck, "its own wreck, the game's name kept")

-- One the game leaves nothing of but flying debris, with a destroyed image: laid for it.
local h = M.place("plankPile", 2500, 400, { destroyed = wreck, destroyed_key = "t:planks" })
check(#player.groundType == 2, "the pile's cover")
local nd = #player.deco
destruction(2500, 400, 60)
d = player.deco[#player.deco]
check(#player.placeables == 0 and #player.groundType == 0 and #player.deco == nd + 1, "destroyed by the game")
check(d.name == "crate2_destroyed" and d.qmArt == "qmmap:t:planks" and d.x == 2500 and M.img(d) == wreck, "its own wreck laid")
check(deleted[#deleted] == h.cheeseID, "its cover by cheeseID")

-- Through the game's builder: everything it put down is one group; cover changed; removed whole.
local s = M.place("sandBags", 1500, 300, { cover = 80 })
check(s.name == "sandBags" and s.size == 14 and s.qmObject == "sandBags", "the game's sandbags")
check(player.deco[#player.deco].qmGroup == s.qmGroup and player.groundType[1].qmGroup == s.qmGroup, "its dirt and cover tagged")
check(player.groundType[1].cover == 80 and player.groundType[2].cover == 80, "cover 80")
check(#M.objects({ object = "sandBags" }) == 1 and #M.objects({ placed = true, list = "placeables" }) == 1, "found")
local decos = #player.deco
check(M.remove(s) and #player.placeables == 0 and #player.groundType == 0, "removed with its cover")
check(#player.deco == decos - 1, "and its dirt, not the wrecks")
check(M.place("sandBags", 1, 1, { cover = false }) and player.groundType[1].cover == 0, "no cover")
M.remove(M.objects({ object = "sandBags" })[1].entry)

-- What a builder clears round its spot shortens the lists: its own piece, cover and all is still
-- told from what was there.
function createBoxCar(x, y)
  local id = randNbr(9999999999)
  player.placeables[#player.placeables + 1] = { name = "boxCar", x = x, y = y, size = 10, rotation = 0, cheeseID = id }
  player.buildings[#player.buildings + 1] = { name = "boxCar", x = x, y = y, rotation = 0, cheeseID = id }
  player.groundType[#player.groundType + 1] = { name = "wood", x = x - 40, y = y - 150, width = 80, length = 300, radius = 0, cover = 50, midpoint = 0, cheeseID = id }
  for i = #player.placeables, 1, -1 do
    local o = player.placeables[i]
    if o.cheeseID ~= id and math.abs(o.x - x) < 200 then deleteRelatedCover(o.cheeseID) table.remove(player.placeables, i) end
  end
end
createCisternWagon = createBoxCar
for _, name in ipairs({ "boxCar", "cisternWagon" }) do
  local keep = player.deco
  player.deco, player.placeables, player.groundType, player.buildings = {}, {}, {}, {}
  M.place("sandBags", 1500, 300)
  M.place("sandBags", 1520, 300)
  local w = M.place(name, 1550, 300, { cover = 13, id = "t" })
  check(w and w.qmPlaced == "t" and #player.groundType == 1 and player.groundType[1].cover == 13, name .. " over sandbags: " .. tostring(w and player.groundType[1].cover))
  check(#player.placeables == 1 and player.deco[1].qmGroup ~= (w and w.qmGroup), name .. ": what was there is not its own")
  player.deco, player.placeables, player.groundType, player.buildings = keep, {}, {}, {}
end

-- Cover on an object without any: a box around it; a table: sides, box or round.
local cr = M.place("crate", 3000, 400, { cover = 40 })
local gb = player.groundType[#player.groundType]
check(gb.cover == 40 and gb.x == 2970 and gb.y == 370 and gb.width == 60 and gb.length == 60, "a box around it")
M.remove(cr)
cr = M.place("crate", 3000, 400, { cover = { shape = "sides", value = 60, width = 20, length = 80, gap = 5 } })
local l, r = player.groundType[#player.groundType - 1], player.groundType[#player.groundType]
check(l.x == 2975 and r.x == 3005 and l.width == 20 and l.length == 80 and l.y == 360 and l.midpoint == 3000 and r.cover == 60, "sides")
M.remove(cr)
cr = M.place("crate", 3000, 400, { cover = { radius = 40 } })
gb = player.groundType[#player.groundType]
check(gb.radius == 40 and gb.x == 3000 and gb.cover == 50, "round")
M.remove(cr)
check(#player.groundType == 0, "all taken with it")

-- A place entry: a line, gap apart; scattered where the map allows.
check(M.place_entry({ object = "crate", count = 3, at = { 1000, 300 }, line = true, gap = 50 }) == 3, "three in a line")
local ys = {}
for _, x in ipairs(M.objects({ object = "crate" })) do ys[#ys + 1] = x.entry.y check(x.entry.x == 1000, "in a column") end
check(ys[1] == 250 and ys[2] == 300 and ys[3] == 350, "50 apart: " .. table.concat(ys, ","))
for _, x in ipairs(M.objects({ object = "crate" })) do M.remove(x.entry) end
-- A line at a named place stays on the map whatever height is rolled; one at a spot is put there.
QM.Conditions = QM.Conditions or {}
do
  local had, y = QM.Conditions.place, nil
  QM.Conditions.place = function() return 1000, y end
  for _, c in ipairs({ { 20, 6, 130 }, { 700, 6, 130 }, { 360, 6, 130 }, { 50, 12, 130 } }) do
    y = c[1]
    M.place_entry({ object = "crate", count = c[2], at = "front", line = true, gap = c[3] })
    local lo, hi = 1e9, -1e9
    for _, x in ipairs(M.objects({ object = "crate" })) do lo, hi = math.min(lo, x.entry.y), math.max(hi, x.entry.y) M.remove(x.entry) end
    if c[2] == 6 then check(lo >= 0 and hi <= 720 and hi - lo == 650, "a line rolled at " .. y .. ": " .. lo .. " to " .. hi)
    else check(lo >= 0 and lo < 130, "one longer than the map, from its top: " .. lo .. " to " .. hi) end
  end
  QM.Conditions.place = had
end
check(M.place_entry({ image = mine, count = 1, at = { 200, 300 } }) == 1, "an image alone")
check(player.placeables[1].name == "crate1" and player.placeables[1].qmObject == "prop", "stands on prop")
M.remove(player.placeables[1])
check(M.place_entry({ object = "nothing" }) == 0, "an unknown object")

-- qm.toml files, and [map] at each battle's start, once.
M.load("t", { place = { { object = "sandBags", image_file = "C:/m/logs.png", count = 2, at = "line", line = true },
  { object = "crate", where = { steps = { 10, 20 } } } } })
check(rawget(_G, "qmmap:t:C:/m/logs.png")[1] == "file logs", "the file loaded under its name")
player.gameState = 1 E.tick() player.gameState = 0 E.tick()
local logs = M.objects({ placed = "map:t" })
check(#logs == 2 and logs[1].entry.qmArt == "qmmap:t:C:/m/logs.png" and logs[1].entry.x >= 750 and logs[1].entry.x <= 850, "two at the line: " .. #logs)
check(#M.objects({ object = "crate" }) == 0, "where: not at step 3")
E.emit("battle_start")
check(#M.objects({ placed = "map:t" }) == 2, "once a battle")
for _, x in ipairs(logs) do M.remove(x.entry) end
-- where is the Campaign's: Classic's own step count does not put the crate down.
player.gameType, player.gainz = 1, 15
E.emit("battle_start")
check(#M.objects({ object = "crate" }) == 0, "where: not in Classic")
for _, x in ipairs(M.objects({ placed = "map:t" })) do M.remove(x.entry) end
player.gameType = 0
E.emit("battle_start")
check(#M.objects({ object = "crate" }) == 1, "where: at step 15 of the Campaign")
for _, x in ipairs(M.objects({ placed = "map:t" })) do M.remove(x.entry) end
player.gainz = 3
-- A Mazocore run's are put down once, also when they are all behind the squad and gone; a new
-- run has its own.
player.mazocore = {}
E.emit("battle_start")
check(#M.objects({ placed = "map:t" }) == 2, "a run's objects")
for _, x in ipairs(M.objects({ placed = "map:t" })) do M.remove(x.entry) end
E.emit("battle_start")
check(#M.objects({ placed = "map:t" }) == 0, "not again when the run goes on")
player.mazocore = {}
E.emit("battle_start")
check(#M.objects({ placed = "map:t" }) == 2, "a new run's")
for _, x in ipairs(M.objects({ placed = "map:t" })) do M.remove(x.entry) end
player.mazocore = nil

-- A condition's place as the battle starts.
local C = QM.Conditions
local n = C.define("t:logs_line", { title = "LOGS LINE", text = "Dug in.",
  place = { { object = "barbWire", count = 2, at = "front", line = true }, { object = "hayStack", aura = { buff = { move_bonus = 5 }, radius = 100 } } } })
check(C.defs["t:logs_line"].place[2].aura.buff == "t:logs_line:place2_aura" and QM.Buffs.defined == "t:logs_line:place2_aura", "an inline aura buff")
player.bc = { { id = n }, { id = 2 }, { id = 3 } }
C.start()
check(#M.objects({ placed = "condition:t:logs_line" }) == 3, "the condition's objects")
local wire = M.objects({ object = "barbWire" })[1].entry
local slow = false
for _, gt in ipairs(player.groundType) do if gt.cheeseID == wire.cheeseID and gt.name == "wire" and gt.slowy == "yes" then slow = true end end
check(slow and wire.rotation == math.rad(90), "wire slows, turned as the game's")
C.start()
check(#M.objects({ placed = "condition:t:logs_line" }) == 3, "not twice")

-- Its aura: on the object, for QM.Buffs to give those near it.
local hay = M.objects({ object = "hayStack" })[1].entry
check(held.placed and hay.qmAura.buff == "t:logs_line:place2_aura" and hay.qmAura.radius == 100 and hay.qmAura.side == "allied", "held through QM.Buffs")
local warned, n0 = nil, held.changed
local real_print = print
print = function(...) warned = table.concat({ ... }, " ") end
local odd = M.place("crate", 2700, 300, { aura = { buff = { move_bonus = 5 } } })
print = real_print
check(odd and odd.qmAura == nil and warned and warned:find("aura.buff is a buff's name", 1, true), "a table for an aura's buff: " .. tostring(warned))
M.remove(odd)
local n = held.changed
M.remove(hay)
check(held.changed == n + 1, "and told when it goes")

-- An ability: at the clicked spot.
local A = QM.Abilities
local G = QM.Ordnance
local wall = A.define("t:wall", { name = "WALL", place = { { object = "sandBags" } } })
player.skill[1] = { id = wall, timer = 0, rarity = 1 }
_G["performPlayerSkill" .. wall](1)
check(mousePrompt == A.prompt, "armed for a spot")
check(G.click(1200, 333) == true, "the click is taken")
local wl = M.objects({ placed = "ability:t:wall" })
check(#wl == 1 and wl[1].entry.x == 1200 and wl[1].entry.y == 333 and player.skill[1].timer > 0, "put down there")
done()
"#,
    );
}

/// A faction's husk for a vehicle the game leaves another's wreck for (the m20 the
/// greyHound's) is its wreck; one for a vehicle with a wreck of its own needs nothing more.
/// A faction's debris is its vehicle's own pieces, also where the game throws another's.
#[test]
fn faction_vehicle_wreck() {
    run(
        &[
            "events_runtime.lua",
            "vehicles_runtime.lua",
            "faction_runtime.lua",
        ],
        r#"
love = { filesystem = { newFileData = function(bytes, name) return { name = name } end },
  graphics = { newImage = function(fd) return { fd.name } end } }
greyHound_husk, m20_husk, sherman_husk = {"gh"}, {"m20"}, {"sh"}
--RUNTIMES--
local p = os.tmpname()
local f = io.open(p, "wb") f:write("png") f:close()
local dir, file = p:match("^(.*)[/\\]([^/\\]+)$")
local R = __qm_factions_runtime
R.load_vehicles({ id = "red", root = dir, vehicles = {
  { tag = "m20", parts = { m20_husk = file } },
  { tag = "sherman", parts = { sherman_husk = file } },
  { tag = "landMattress", debris = { file, file } } } })
os.remove(p)
check(m20_husk[1] == file, "the husk is set")
local own = QM.Vehicles.debris.landMattress
check(own and #own == 2 and rawget(_G, own[1])[1] == file, "the landMattress's own debris")
check(rawget(_G, "landMattress_debris1") ~= nil, "named as its pieces")
check(QM.Vehicles.wrecks.m20 and QM.Vehicles.wrecks.m20.name == "m20_husk", "the m20's wreck is its husk")
check(QM.Vehicles.wrecks.sherman == nil, "the sherman's own wreck needs nothing")
done()
"#,
    );
}

/// A faction's debris image that stands for several of the game's pieces is shown at the
/// size of the first; one at the game's size keeps it when its wreck throws another vehicle's
/// piece in its place.
#[test]
fn faction_debris_sizes() {
    run(
        &[
            "events_runtime.lua",
            "vehicles_runtime.lua",
            "faction_runtime.lua",
        ],
        r#"
-- Sizes kept per image object, as the loader keeps them; a file's own size is in its name.
local shown = setmetatable({}, { __mode = "k" })
local function img(name, w, h)
  local o = { name = name, rw = w, rh = h }
  function o:getWidth() return shown[self] and shown[self][1] or self.rw end
  function o:getHeight() return shown[self] and shown[self][2] or self.rh end
  return o
end
local function set(i, w, h)
  if w == i.rw and h == i.rh then shown[i] = nil else shown[i] = { w, h } end
  return true
end
__qm_asset_override = function(name, new)
  local old = rawget(_G, name)
  if type(old) ~= "table" or old == new then return end
  if old:getWidth() ~= new.rw or old:getHeight() ~= new.rh then set(new, old:getWidth(), old:getHeight()) end
end
QM = { Sprites = {
  matchSize = function(i, other) return set(i, other:getWidth(), other:getHeight()) end,
  scaleOf = function(i) local s = shown[i] return s and s[1] / i.rw or 1, s and s[2] / i.rh or 1 end,
  transformOf = function() return nil end,
  setTransform = function() return true end } }
love = { filesystem = { newFileData = function(bytes, name) return { name = name } end },
  graphics = { newImage = function(fd)
    local w, h = fd.name:match("_(%d+)x(%d+)%.png$")
    return img(fd.name, tonumber(w), tonumber(h))
  end } }
function randNbr(n) return 1 end
player = { deployedVehicles = {}, deco = {}, particles = {} }
for i = 1, 3 do rawset(_G, "sherman_debris" .. i, img("sherman_debris" .. i, 10 + i, 8 + i)) end
panzer4_debris8 = img("panzer4_debris8", 30, 5)
function shermanExplo(veh)
  for _ = 1, 2 do player.particles[#player.particles + 1] = { sprite = "panzer4_debris8" } end
end
--RUNTIMES--
local base = os.tmpname()
local dir, stem = base:match("^(.*)[/\\]([^/\\]+)$")
local function file(name)
  local p = dir .. "/" .. stem .. name
  local h = io.open(p, "wb") h:write("png") h:close()
  return stem .. name, p
end
-- Two images over three pieces: the first cut at twice piece 1's size, the second at piece 2's.
local r1, p1 = file("_a_22x18.png")
local r2, p2 = file("_b_12x10.png")
__qm_factions_runtime.load_vehicles({ id = "red", root = dir, vehicles = {
  { tag = "sherman", debris = { r1, r2 } } } })
os.remove(p1) os.remove(p2) os.remove(base)
local one, two = sherman_debris1, sherman_debris2
check(sherman_debris3 == one, "piece 3 is the first image again")
check(one:getWidth() == 11 and one:getHeight() == 9,
  "at the first piece's size, not the third's: " .. one:getWidth() .. "x" .. one:getHeight())
check(two:getWidth() == 12 and two:getHeight() == 10, "the second at its own piece's")
QM.Vehicles.wrap()
shermanExplo({ tag = "sherman" })
check(player.particles[2].sprite == "qmdebris:sherman:2", "the panzer4's pieces are its own in turn")
check(two:getWidth() == 12 and two:getHeight() == 10,
  "a piece at the game's size keeps it: " .. two:getWidth() .. "x" .. two:getHeight())
check(one:getWidth() == 11, "and the first keeps its own")
done()
"#,
    );
}

/// Unit art: variants by weight over 1000 soldiers, kept once picked; a frame a variant lacks
/// is the unit's; a class look ahead of the variant that follows the class; where blocks; the
/// corpse; a save without the mod; a vehicle's parts.
#[test]
fn unit_art() {
    run(
        &["events_runtime.lua", "where_runtime.lua", "art_runtime.lua"],
        r#"
math.randomseed(7)
love = { math = { random = function() return math.random() end } }
sarge_idle, sarge_fire, sarge_dead, axis_idle = {"sarge idle"}, {"sarge fire"}, {"sarge dead"}, {"axis idle"}
desertIdle, desertDead, medicIdle, lateIdle = {"desert idle"}, {"desert dead"}, {"medic idle"}, {"late idle"}
player = { gameType = 1, gainz = 1, deco = {} }
--RUNTIMES--
local A = QM.Art
local desert = A.variant("sarge", "desert", { weight = 3, images = { idle = desertIdle, dead = "desertDead" } })
A.base("sarge", 1)
check(desert == "qmart:sarge:desert" and rawget(_G, desert .. "_idle") == desertIdle and rawget(_G, desert .. "_dead") == desertDead, "its frames as globals")

local n = 0
local men = {}
for i = 1, 1000 do
  local s = { tag = "sarge", faction = "allied", spec = "rifle" }
  men[i] = s
  if __qm_art(s, "_idle", true) == desertIdle then n = n + 1 end
end
check(n > 700 and n < 800, "3 to 1 over 1000 soldiers: " .. n)
local d, o
for _, s in ipairs(men) do
  if s.qmArt == desert then d = d or s elseif s.qmArt == false then o = o or s end
end
check(d and o, "both picked")
check(__qm_art(d, "_fire", true) == sarge_fire, "a frame the variant lacks is the unit's")
check(__qm_art(o, "_idle", true) == sarge_idle, "the unit itself")
for _ = 1, 20 do check(__qm_art(d, "_idle", true) == desertIdle, "kept") end

-- A class look, ahead of the variant; it follows the class.
A.class_look("medic", { images = { idle = medicIdle } })
d.spec = "medic"
check(__qm_art(d, "_idle", true) == medicIdle, "the medic's look")
check(__qm_art(d, "_fire", true) == sarge_fire, "a frame the look lacks: his variant's, else the unit's")
d.spec = "rifle"
check(__qm_art(d, "_idle", true) == desertIdle, "back to his variant")
local axis = { tag = "axis", faction = "axis", spec = "medic" }
check(__qm_art(axis, "_idle", true) == axis_idle and axis.qmArt == nil, "the other side and a unit with no variants")

-- A class look for some units only; another for other units of the class; one for the rest.
french_idle, gunIdle, cgunIdle = {"french idle"}, {"saw gunner idle"}, {"cts gunner idle"}
local fr = { tag = "french", faction = "allied", spec = "medic", qmArt = false }
check(__qm_art(fr, "_idle", true) == medicIdle, "a look with no tags: every unit")
A.class_look("gunner", { images = { idle = gunIdle }, tags = { "allied", "sarge" } })
fr.spec = "gunner"
check(__qm_art(fr, "_idle", true) == french_idle, "a look on other units: his unit's")
d.spec = "gunner"
check(__qm_art(d, "_idle", true) == gunIdle, "a look on his unit")
A.class_look("gunner", { images = { idle = cgunIdle }, tags = { "french" } })
check(__qm_art(fr, "_idle", true) == cgunIdle and __qm_art(d, "_idle", true) == gunIdle, "one look a unit")
A.class_look("gunner", { images = { idle = medicIdle } })
check(__qm_art({ tag = "para", faction = "allied", spec = "gunner" }, "_idle", true) == medicIdle, "the rest")
check(__qm_art(fr, "_idle", true) == medicIdle, "the last set that fits him")
A.class_look("gunner", { images = { idle = lateIdle }, tags = { "tank_crew" } })
check(__qm_art({ tag = "grunt", qmUnit = "tank_crew", faction = "allied", spec = "gunner" }, "_idle", true) == lateIdle,
  "a tank's crew by its mark")
check(__qm_art({ tag = "grunt", faction = "allied", spec = "gunner" }, "_idle", true) == medicIdle, "not a plain grunt")
d.spec = "rifle"

-- where: steps 5 to 10 of a Campaign; anywhere outside one.
A.variant("grunt", "late", { images = { idle = lateIdle }, where = { steps = { 5, 10 } } })
grunt_idle = {"grunt idle"}
local g = { tag = "grunt", faction = "allied" }
check(__qm_art(g, "_idle", true) == lateIdle, "outside a Campaign it comes")
player.gameType, player.gainz = 0, 1
local h = { tag = "grunt", faction = "allied" }
check(__qm_art(h, "_idle", true) == grunt_idle and h.qmArt == false, "not at step 1")
player.gainz = 6
local k = { tag = "grunt", faction = "allied" }
check(__qm_art(k, "_idle", true) == lateIdle, "at step 6")

-- His corpse keeps the look; a save without the mod draws the game's.
player.deco[1] = { name = "sarge_dead" }
__qm_art_deco(player.deco[1], d, "_dead")
check(player.deco[1].name == desert .. "_dead" and player.deco[1].qmBase == "sarge_dead", "the corpse")
player.deco[2] = { name = "sarge_dead" }
__qm_art_deco(player.deco[2], o, "_dead")
check(player.deco[2].name == "sarge_dead" and player.deco[2].qmBase == nil, "the unit's own corpse")
-- Charred: the look's burnt body where it has one; what the game compares stays its own name.
allied_deadBBQ, axis_deadBBQ = {"burnt"}, {"burnt"}
local charred = { name = "allied_deadBBQ" }
__qm_art_burnt(charred, player.deco[1])
check(charred.name == "allied_deadBBQ" and charred.qmBase == nil, "a look with no burnt body: the game's")
rawset(_G, desert .. "_deadBBQ", {"desert burnt"})
__qm_art_burnt(charred, player.deco[1])
check(charred.name == desert .. "_deadBBQ" and charred.qmBase == "allied_deadBBQ", "the look's burnt body")
local plain = { name = "allied_deadBBQ" }
__qm_art_burnt(plain, { name = "axis_dead" })
check(plain.name == "allied_deadBBQ" and plain.qmBase == nil, "a corpse with no look: the game's")
check(__qm_corpse[player.deco[1].qmBase] and __qm_corpse[charred.qmBase] and not __qm_corpse.ss_dead, "the corpses a blast clears")
-- Burnt to death: his look's, else the unit's own.
local burnt, none = { name = "allied_deadBBQ" }, { name = "allied_deadBBQ" }
__qm_art_deco(burnt, d, "_deadBBQ")
__qm_art_deco(none, o, "_deadBBQ")
check(burnt.name == desert .. "_deadBBQ" and burnt.qmBase == "allied_deadBBQ" and none.name == "allied_deadBBQ", "burnt to death")
player.deco[3] = burnt
rawset(_G, desert .. "_deadBBQ", nil)
rawset(_G, desert .. "_dead", nil)
rawset(_G, desert .. "_idle", nil)
A.tidy()
check(player.deco[1].name == "sarge_dead" and player.deco[3].name == "allied_deadBBQ", "tidied")
d.spec = "rifle"
check(__qm_art(d, "_idle", true) == sarge_idle, "a look the mod no longer has: the game's")

-- A vehicle's parts: its variant's, else the tag's.
shermanBody, shermanTurret, qmv_lateBody = {"b"}, {"t"}, {"late b"}
local v = { tag = "sherman", qmArt = "qmv_late" }
check(__qm_art(v, "Body") == qmv_lateBody and __qm_art(v, "Turret") == shermanTurret, "a vehicle's parts")
check(__qm_art({ tag = "sherman" }, "Body") == shermanBody, "the game's vehicle")

-- Each frame of a variant or class look is shown at the size of the unit's own frame it stands
-- in for; one given by name is left as is; a pose frame takes the unit's frame of that state.
local sized = {}
__qm_sprite_inherit = function(old, new, name) sized[name] = old end
allied_idle, allied_bazooka, allied_bazookaFired = {"allied idle"}, {"allied zook"}, {"allied fired"}
local bigIdle, at4Zook, lookFired = {"big idle"}, {"at4 zook"}, {"look at4 fired"}
local tall = A.variant("allied", "tall", { images = { idle = bigIdle, at4_bazooka = at4Zook, fire = "sarge_fire" } })
check(sized[tall .. "_idle"] == allied_idle, "a variant's frame: the unit's size")
check(sized[tall .. "_at4_bazooka"] == allied_bazooka, "a pose frame: the unit's frame of that state")
check(sized[tall .. "_fire"] == nil, "a frame given by name is left as is")
local scorched = A.variant("sarge", "scorched", { weight = 0, images = { deadBBQ = {"scorched"} } })
check(sized[scorched .. "_deadBBQ"] == allied_deadBBQ, "a burnt body for a unit with none: the game's burnt body")
local engy = A.class_look("engy", { images = { at4_bazookaFired = lookFired } })
check(sized[engy .. "_at4_bazookaFired"] == allied_bazookaFired, "a class look with no units: the side's unit")
cgun2 = {"cts gunner 2"}
local cg = A.class_look("sapper", { images = { idle = cgun2 }, tags = { "french" } })
check(sized[cg .. "_idle"] == french_idle, "a class look for some units: their frame")

-- A launcher's pose: his look's, his variant's or his unit's pose frame while he aims and fires;
-- drawn in any other state, the pose is over.
allied_at4_bazooka = {"unit at4"}
local s = { tag = "allied", faction = "allied", spec = "rifle", qmArt = tall, qmPose = "at4" }
check(__qm_art(s, "_bazooka", true) == at4Zook, "the variant's pose frame")
check(__qm_art(s, "_bazookaFired", true) == allied_bazookaFired, "one no one has: the plain frame")
s.spec = "engy"
check(__qm_art(s, "_bazookaFired", true) == lookFired, "the class look's pose frame")
check(__qm_art(s, "_bazooka", true) == at4Zook, "the look lacks it: the variant's")
local u = { tag = "allied", faction = "allied", spec = "rifle", qmArt = false, qmPose = "at4" }
check(__qm_art(u, "_bazooka", true) == allied_at4_bazooka, "the unit's own pose frame")
check(__qm_art(u, "_idle", true) == allied_idle and u.qmPose == nil, "another state ends the pose")
check(__qm_art(u, "_bazooka", true) == allied_bazooka, "then the plain frame")
para_bazooka, para_at4_bazooka = {"para zook"}, {"para at4"}
check(__qm_art({ tag = "para", faction = "neutral", qmPose = "at4" }, "_bazooka", true) == para_at4_bazooka, "a unit with no art of its own")
check(__qm_art({ tag = "para", faction = "neutral" }, "_bazooka", true) == para_bazooka, "and without a pose")
done()
"#,
    );
}

/// vehicle_damage on ordnance: each vehicle's multiplier (variant, tag, armour level, default)
/// on what the ordnance's explosion rolls against it, set off directly, by a grenade's blast or
/// from the game's queue; any other explosion, and one the ordnance's sets off in turn, as rolled.
#[test]
fn ordnance_vehicle_damage() {
    run(
        &["events_runtime.lua", "ordnance_runtime.lua"],
        r#"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end } }
function distanceCheck() return 0 end
function delayUpdate(dt) if queue_runs then queue_runs(dt) end end
player = { explosions = {}, particles = {}, planes = {}, delayedAction = {}, deployedTroops = {},
  deployedVehicles = {
    { tag = "tiger", armor = 2 }, { tag = "jeep", armor = 1 }, { tag = "sherman", armor = 2 },
    { tag = "sherman", armor = 2, qmVariant = "t:abrams" },
  } }
hits = {}
-- The game's createExplosion, cut down: each vehicle in reach rolls 10; a "chain" explosion
-- sets off a "secondary" one first, as a vehicle blowing up does.
function createExplosion(kind, x, y, dad)
  player.explosions[#player.explosions + 1] = { tag = kind, x = x, y = y }
  local e = player.explosions[#player.explosions]
  if kind == "chain" then createExplosion("secondary", x, y, nil) end
  for _, v in ipairs(player.deployedVehicles) do
    hits[kind .. ":" .. (v.qmVariant or v.tag)] = __qm_ord_vehicle_scale(e, v, 10)
  end
end
--RUNTIMES--
local G = QM.Ordnance
local at = G.register({ id = "t:at", kind = "artillery", explosion = "shell",
  vehicle_damage = { armor_1 = 2, tiger = 0.5, default = 1.5, ["t:abrams"] = 0, bad = -1 } })
check(at.vehicle_damage and at.vehicle_damage.tiger == 0.5 and at.vehicle_damage.bad == nil, "a bad entry left out")
G.register({ id = "t:plain", kind = "artillery", explosion = "plainShell" })
local drop = G.register({ id = "t:drop", kind = "drop", vehicle_damage = { default = 2 } })
check(drop and drop.vehicle_damage == nil, "a drop has none")

-- Set off directly.
local e = G.explode(at, nil, "shell", 1, 2, nil)
check(hits["shell:tiger"] == 5, "tiger by tag: " .. tostring(hits["shell:tiger"]))
check(hits["shell:jeep"] == 20, "jeep by armour: " .. tostring(hits["shell:jeep"]))
check(hits["shell:sherman"] == 15, "sherman by default: " .. tostring(hits["shell:sherman"]))
check(hits["shell:t:abrams"] == 0, "the variant before its tag: " .. tostring(hits["shell:t:abrams"]))
check(e and e.qmOrdnance == "t:at", "the explosion is marked")
check(__qm_ord_vehicle_scale(e, { tag = "tiger", armor = 2 }, 3) == 2, "rounded: 1.5 to 2")

-- Another explosion, and an ordnance without the key, as rolled.
createExplosion("mine", 1, 2, nil)
check(hits["mine:tiger"] == 10 and hits["mine:jeep"] == 10, "the game's own explosion")
G.explode(G.byId["t:plain"], nil, "plainShell", 1, 2, nil)
check(hits["plainShell:jeep"] == 10, "ordnance without vehicle_damage")

-- What the ordnance's explosion sets off is not the ordnance's.
G.explode(at, nil, "chain", 1, 2, nil)
check(hits["chain:jeep"] == 20 and hits["secondary:jeep"] == 10, "a chained explosion as rolled: "
  .. tostring(hits["chain:jeep"]) .. " " .. tostring(hits["secondary:jeep"]))
check(G.now == nil, "nothing left set")

-- From the game's queue: a round queued as the ordnance's goes off as it.
local a = { action = "createExplosion", arg1 = "shell", arg2 = 5, arg3 = 6, arg4 = 0, arg5 = 0 }
G.markQueued(a, at)
check(a.action == "createExplosion" and a.qmOrdnance == "t:at", "marked, its action the game's (a save loads without the mod)")
local b = { action = "createExplosion", arg1 = "plainShell", arg2 = 1, arg3 = 1, arg4 = 0, arg5 = { soldierId = 3 } }
G.markQueued(b, G.byId["t:plain"])
local c = { action = "createExplosion", arg1 = "smoke", arg2 = 70, arg3 = 80 }
G.markQueued(c, G.register({ id = "t:smoker", kind = "mortar", explosion = "smoke" }))
local game_queue, late = {}, { action = "createExplosion", arg1 = "shell", timer = 9 }
G.markQueued(late, at)
a.timer, b.timer, c.timer = 1, 1, 1
player.delayedAction = { a, b, c, late }
-- The game's queue skips the action after one it ran, until the next step.
queue_runs = function(dt)
  for i, q in ipairs(player.delayedAction) do
    q.timer = q.timer - dt
    if q.timer <= 0 then
      _G[q.action](q.arg1, q.arg2, q.arg3, q.arg4, q.arg5)
      table.remove(player.delayedAction, i)
    end
  end
end
local smoked
function smokeBlast(x, y) smoked = x .. "," .. y end
local ribbon
local game_explosion = createExplosion
function createExplosion(kind, x, y, dad, source) ribbon = source return game_explosion(kind, x, y, dad) end
hits, player.explosions = {}, {}
G.install()
delayUpdate(1)
check(hits["shell:jeep"] == 20, "the queued round: " .. tostring(hits["shell:jeep"]))
check(b.action == "createExplosion" and #player.delayedAction == 2, "one the game skipped keeps the game's action")
check(smoked == "70,80" and #player.explosions == 1, "a mortar's smoke is the game's smoke: " .. tostring(smoked))
delayUpdate(1)
check(player.explosions[2] and player.explosions[2].qmOrdnance == "t:plain" and hits["plainShell:jeep"] == 10,
  "marked as its ordnance's without vehicle_damage, the damage as rolled")
check(ribbon == b.arg5, "and what the game passes along with it")
check(late.action == "createExplosion" and #player.delayedAction == 1, "the one not due waits")
createExplosion = game_explosion
-- Saved by an older QuarterMaster, under the ordnance's own name.
check(type(_G["__qm_ord_boom t:at"]) == "function", "a round from an older save goes off")

-- The game's grenade effects as an explosion, on all that is called in.
for _, kind in ipairs({ "artillery", "airstrike" }) do
  smoked, player.explosions, player.delayedAction, G.queue = nil, {}, {}, {}
  G.register({ id = "t:smoke_" .. kind, kind = kind, explosion = "smoke", shots = 1, spread = 0, delay = 0, interval = 0 })
  G.callIn("t:smoke_" .. kind, 5, 6)
  delayUpdate(20)
  check(smoked == "5,6" and #player.explosions == 0, kind .. " with smoke: " .. tostring(smoked))
end
smoked = nil
check(G.explode(at, nil, "smoke", 1, 2, nil) == nil and smoked == "1,2", "an aircraft's crash too")

-- An error in the game's code leaves nothing set.
local ok = pcall(G.explode, at, function() error("boom") end, "shell", 1, 2, nil)
check(not ok and G.now == nil, "an error passes through and clears")
done()
"#,
    );
}

/// Combat events: every way the game kills a soldier or a vehicle is told once, with its
/// killer and weapon; soldiers taken off the field are not; promotions and battle results.
#[test]
fn combat_events() {
    run(
        &["events_runtime.lua", "combat_events_runtime.lua"],
        r#"
player = { deployedTroops = {}, deployedVehicles = {}, explosions = {}, gameState = 0 }
local T, V = player.deployedTroops, player.deployedVehicles
local function soldier(id, faction, x, health)
  T[#T + 1] = { id = id, faction = faction, x = x, y = 100, health = health or 100, dead = 0,
    onFire = 0, rank = 0, weapon = { tag = faction == "allied" and "m1garand" or "kar98" } }
  return T[#T]
end
function convertedId(id) for i, d in ipairs(T) do if d.id == id then return i end end return -1 end
-- The game's: death only marks; a bullet takes health and the next frame's update calls death.
function death(d) if d.health <= 0 and d.dead == 0 then d.dead = 1 end end
local deathGame = death
function soldierHit(a1, a2) local t = T[convertedId(a2)] t.health = t.health - 50 end
function gib(d) d.x, d.y, d.dead, d.health = 10000, 10000, 1, 0 end
function soldierHit2(a1, a2)
  local t = T[a2] t.health = t.health - 200
  if t.gibMe then gib(t) return end
  if t.health <= 0 and t.dead == 0 then t.dead = 1 end
end
function cqc(a, d) d.health = 0 death(d) end
function createExplosion(tag, x, y, dad)
  player.explosions[#player.explosions + 1] = { tag = tag, dad = dad }
  for _, d in ipairs(T) do
    if d.dead == 0 and math.abs(d.x - x) < 50 then d.health = d.health - 200 d.dead = 1 end
  end
  for _, v in ipairs(V) do
    if math.abs(v.x - x) < 50 then
      v.health = v.health - 1000
      for _, pid in ipairs(v.passengers) do
        local w = T[convertedId(pid)]
        w.health, w.x, w.y, w.dead = 0, v.x, v.y, 1
      end
      v.passengers = {}
      soldier(999, "axis", v.x, 0) T[#T].dead = 1 -- the body for a crew member with no soldier
    end
  end
end
function bazookaHit(a1, a2, a3, a4) createExplosion("faustExplosion", a1, a2, a3, a4) end
function fireUpdate() for _, d in ipairs(T) do if d.x == 700 then d.health = d.health - 500 end end end
function soldierAI(s) if s.onFire > 0 then s.health = s.health - 500 if s.health <= 0 and s.dead == 0 then s.dead = 1 end end end
function promoSelectButton() local d = T[convertedId(specID)] d.rank = d.rank + 1 end
function skillSelectButton() local d = T[convertedId(specID)] d.skillUpgrade = (d.skillUpgrade or 0) + 1 end
function postMissionAdmin() player.gameState = 1 end
-- The game's: a solid shot, and an explosion's hit on a vehicle, with the explosion for the gun.
function ATdirectHit(veh, target, damage)
  target.health = target.health - damage
  if target.health <= 0 then target.dead = 1 end
end
--RUNTIMES--
local E = QM.Events
local kills, wrecks, promos, results = {}, {}, {}, {}
check(death == deathGame, "nothing wrapped before a mod listens")
E.on("soldier_killed", function(v, k, w) kills[#kills + 1] = { v = v, k = k, w = w } end)
E.on("vehicle_destroyed", function(v, k, w) wrecks[#wrecks + 1] = { v = v, k = k, w = w } end)
E.on("promoted", function(s, r) promos[#promos + 1] = { s = s, r = r } end)
local levels = {}
E.on("skill_level", function(s, l) levels[#levels + 1] = { s = s, l = l } end)
E.on("battle_won", function(how) results[#results + 1] = "won " .. how end)
E.on("battle_lost", function(how) results[#results + 1] = "lost " .. how end)
E.on("battle_end", function() results[#results + 1] = "end" end)
check(death ~= deathGame, "listening wraps the game's functions")
local function last() return kills[#kills] end

local gi = soldier(1, "allied", 0)
local fritz = soldier(2, "axis", 300, 40)
E.tick()
soldierHit(1, 2)
check(#kills == 0, "the hit alone tells nothing")
death(fritz)
check(#kills == 1 and last().v == fritz and last().k == gi and last().w == "m1garand", "a bullet, dead on the next frame")
death(fritz)
E.tick()
check(#kills == 1, "told once")

local hans = soldier(3, "axis", 320, 60)
soldierHit(1, 3)
hans.health = 0 -- bleeding, in the game's update
death(hans)
check(#kills == 2 and last().k == gi and last().w == "bleed", "bled out, to the wound's maker")

local tank = { id = 1, tag = "sherman", faction = "allied", x = 900, health = 500, dead = 0, passengers = {} }
V[1] = tank
local karl = soldier(4, "axis", 340)
soldierHit2(1, convertedId(4))
check(#kills == 3 and last().v == karl and last().k == tank and last().w == "vehicle_gun", "a vehicle's machine gun")

local blown = soldier(14, "axis", 345, 500) blown.gibMe = true
soldierHit2(1, convertedId(14))
check(#kills == 4 and last().v == blown and last().k == tank and last().w == "vehicle_gun", "blown apart alive, off the field")
local otto = soldier(5, "axis", 360)
cqc(gi, otto)
check(#kills == 5 and last().v == otto and last().k == gi and last().w == "melee", "melee, to the other")

local panzer = { id = 2, tag = "panzer4", faction = "axis", x = 500, health = 800, dead = 0, passengers = { 7 } }
V[2] = panzer
local crew = soldier(7, "axis", 10000) crew.y, crew.dead, crew.health = 10000, 1, 0
local near = soldier(6, "axis", 510)
E.tick()
check(#kills == 5, "a crew member is off the field, not dead")
local n = #kills
bazookaHit(500, 100, 1.57, gi)
local seen = {}
for i = n + 1, #kills do seen[kills[i].v.id] = kills[i] end
check(seen[6] and seen[6].k == gi and seen[6].w == "explosion", "an explosion, to the gun's shooter")
check(seen[7] and seen[7].k == gi, "a crew member killed in the vehicle")
check(seen[999] and seen[999].k == gi, "the body put down for a crew member")
check(#kills == n + 3, "three told")
panzer.dead = 1 -- the vehicle's update, a frame later
E.tick()
check(#wrecks == 1 and wrecks[1].v == panzer and wrecks[1].k == gi and wrecks[1].w == "explosion", "the vehicle, on the next frame")
E.tick()
check(#wrecks == 1, "the vehicle told once")
-- A gun's solid shot, after another's hit; and an explosion that hits through the same function.
local tiger = { id = 3, tag = "tiger", faction = "axis", x = 1500, health = 800, dead = 0, passengers = {} }
V[3] = tiger
E.tick()
QM.Events.combat.last[tiger] = { killer = gi, weapon = "explosion", seq = 0 }
ATdirectHit(tank, tiger, 900)
check(#wrecks == 2 and wrecks[2].v == tiger and wrecks[2].k == tank and wrecks[2].w == "vehicle_gun", "a direct hit: the gun that fired: " .. tostring(#wrecks))
local stug = { id = 4, tag = "stug", faction = "axis", x = 1500, health = 800, dead = 0, passengers = {} }
V[3] = stug
E.tick()
local boom = QM.Events.combat
boom.watch(boom.newCause(gi, "t:rocket"), nil, function() ATdirectHit({ tag = "faustExplosion" }, stug, 900) end)
check(#wrecks == 3 and wrecks[3].k == gi and wrecks[3].w == "t:rocket", "an explosion's hit keeps its cause: " .. tostring(wrecks[#wrecks].w))
V[3] = nil
-- The game's Campaign memorial queues a copy of the shooter (CampaignMemorial.launch): the live
-- one is told as the killer.
local copied = soldier(15, "axis", 800)
n = #kills
bazookaHit(800, 100, 1.57, { x = gi.x, y = gi.y, id = gi.id, faction = gi.faction, tag = "rifle", vehicle = false })
check(#kills == n + 1 and last().v == copied and last().k == gi, "a copy of the shooter is the live one")

local mortared = soldier(8, "axis", 610)
QM.Ordnance = { now = { g = { id = "t:shell" }, at = #player.explosions + 1 } }
createExplosion("mortarExplosion", 600, 100, nil)
QM.Ordnance = nil
check(last().v == mortared and last().k == nil and last().w == "t:shell", "ordnance by its id")

local burning = soldier(9, "axis", 650) burning.onFire = 3
E.tick()
soldierAI(burning, 1)
check(last().v == burning and last().w == "fire", "burning")
local scorched = soldier(10, "axis", 700)
E.tick()
fireUpdate()
death(scorched)
check(last().v == scorched and last().w == "fire" and last().k == nil, "fire on the ground")

local left = soldier(11, "allied", 50)
E.tick()
left.x, left.y, left.dead, left.health = 10000, 10000, 1, 0
local other = soldier(12, "axis", 800)
E.tick()
n = #kills
other.dead = 1 -- some other code
E.tick()
check(#kills == n + 1 and last().v == other and last().w == nil, "a death by other code, on the next frame")
check(not (function() for _, k in ipairs(kills) do if k.v == left then return true end end end)(), "leaving the map is not a death")
local corpse = soldier(13, "axis", 820) corpse.dead = 1
E.tick()
check(last().v ~= corpse, "a soldier put down dead is not told")

specID = 1
promoSelectButton()
check(#promos == 1 and promos[1].s == gi and promos[1].r == 1, "promoted")
specID = 1
skillSelectButton()
check(#levels == 1 and levels[1].s == gi and levels[1].l == 1, "his next skill level")

player.ui_mapReset, player.ui_sack = 1, 0
postMissionAdmin()
E.tick()
check(results[1] == "won advanced" and results[2] == "end", "won, before battle_end: " .. table.concat(results, ","))
player.gameState = 0 E.tick()
player.ui_mapReset, player.ui_sack = 0, 1
postMissionAdmin()
check(results[#results] == "lost retreated", "retreated")
player.ui_sack, player.ui_squadLostFade = 0, 300
postMissionAdmin()
check(results[#results] == "lost squad_lost", "squad lost")
player.gameType, player.mnb2Miss = 1, 10
postMissionAdmin()
check(results[#results] == "lost overrun", "10 over the line in another Classic mode")
player.gameType = 0
postMissionAdmin()
check(results[#results] == "lost squad_lost", "the Campaign, with a count left from Classic")
player.mnb2SubGame, player.mnb2Miss = 8, 3
postMissionAdmin()
check(results[#results] == "won held", "trench held")
player.mnb2Miss = 12
postMissionAdmin()
check(results[#results] == "lost overrun", "trench overrun")
-- As the game ends Trench mode: its screen open and the fade put back to 250 first.
player.gameType, player.ui_squadLostFade, player.mnb2Miss, menuPage = 1, 250, 4, 20
postMissionAdmin()
check(results[#results] == "won held", "trench held, as the game ends it: " .. tostring(results[#results]))
local n_results = #results
menuPage = 10
postMissionAdmin()
check(results[#results] == "won held" and #results == n_results, "not another end on another page")

local ok = pcall(soldierHit, 1, 4242)
check(not ok and QM.Events.combat.cause == nil, "an error passes through and clears the cause")
for _, k in ipairs(kills) do check(E.combat.last[k.v] == nil, "a death told is forgotten") end
for _, k in ipairs(wrecks) do check(E.combat.last[k.v] == nil, "a wreck told is forgotten") end
done()
"#,
    );
}

/// The end of a Classic battle: the game saves its profile and goes back to the Campaign's inside
/// postMissionAdmin. The result, battle_end, QM.Debrief and QM.Ribbons go by the battle's profile,
/// what they keep is in its save, and a ribbon still passes on to the Campaign.
#[test]
fn classic_battle_end_goes_by_its_own_save() {
    run(
        &[
            "events_runtime.lua",
            "save_runtime.lua",
            "combat_events_runtime.lua",
            "where_runtime.lua",
            "debrief_runtime.lua",
            "ribbons_runtime.lua",
        ],
        r#"
local function copy(v)
  if type(v) ~= "table" then return v end
  local o = {}
  for k, x in pairs(v) do o[k] = copy(x) end
  return o
end
local ser = function(t) return copy(t) end
package.loaded["includes/ser"] = ser
local clock, printed = 0, {}
love = { timer = { getTime = function() return clock end },
  graphics = { getFont = function() end, setFont = function() end, printf = function(t) printed[#printed + 1] = t[2] end } }
disk = {}
ProfileStore = {
  save = function(slot, p) disk[slot] = require("includes/ser")(copy(p)) return true end,
  load = function(slot) local p = copy(disk[slot]) QM.Events.loading(slot, p) return p end,
}
function death() end
function announceRibbon() end
function postMNB2Mission()
  player.battles = (player.battles or 0) + 1
  player.ui_gameStarted = 0
  if not ProfileStore.save("saveMNB2.lua", player) then return false end
  local ribs = copy(player.ribs)
  player = ProfileStore.load("saveMNB3.lua")
  for _, r in ipairs(ribs) do player.ribs[#player.ribs + 1] = r end
  player.gameType = 0
  ProfileStore.save("saveMNB3.lua", player)
end
function postMissionAdmin()
  player.ui_squadLostFade, player.gameState = 0, 1
  if player.gameType == 0 then ProfileStore.save("saveMNB3.lua", player) else postMNB2Mission() end
end
disk["saveMNB3.lua"] = { name = "campaign", gameType = 0, gameState = 1, ribs = {}, deployedTroops = {} }
player = { name = "classic", gameType = 1, mnb2SubGame = 0, gameState = 1, ribs = {}, deployedTroops = {} }
--RUNTIMES--
local E, S, seen = QM.Events, QM.Save, {}
local told = {}
QM.Ribbons.define("t:medal", { name = "Medal" })
E.on("battle_lost", function(how)
  told[#told + 1] = "lost " .. how .. " " .. player.name
  S.set("example_mod", "lost", (S.get("example_mod", "lost") or 0) + 1)
end)
E.on("battle_end", function()
  told[#told + 1] = "end " .. player.name
  S.set("example_mod", "ended", true)
  QM.Ribbons.give("t:medal")
end)
E.on("battle_start", function() told[#told + 1] = "start " .. player.name end)
E.on("battle_won", function(how) told[#told + 1] = "won " .. how .. " " .. player.name end)
QM.Debrief.add("example_mod", function(r)
  return r.screen .. " " .. r.how .. " " .. r.mode .. " in " .. player.name .. ": " .. tostring(S.get("example_mod", "lost"))
end)
E.tick()
player.gameState = 0
E.tick()
player.ui_squadLostFade = 300
postMissionAdmin()
for _ = 1, 3 do E.tick() end
check(table.concat(told, ", ") == "start classic, lost squad_lost classic, end classic", "each once, in order: " .. table.concat(told, ", "))
check(player.name == "campaign", "the game goes on with the Campaign")
local classic, campaign = disk["saveMNB2.lua"], disk["saveMNB3.lua"]
check(classic.mod_save_example_mod.lost == 1 and classic.mod_save_example_mod.ended and classic.battles == 1, "kept in the battle's save")
check(campaign.mod_save_example_mod == nil, "and not in the Campaign's")
check(classic.qm_ribbons and classic.qm_ribbons[1].id == "t:medal", "the ribbon in the battle's save")
check(QM.Ribbons.has("t:medal") and campaign.qm_ribbons and campaign.qm_ribbons[1].id == "t:medal", "and passed on to the Campaign")
__qm_debrief_draw("classic")
clock = 5
__qm_debrief_draw("classic")
check(printed[#printed] == "classic squad_lost classic in classic: 1", "the lines go by it too, whenever the screen opens: " .. tostring(printed[#printed]))

-- The Campaign as before: the result after the game's own end and save, battle_end a frame later.
told = {}
player.gameState = 0
E.tick()
player.ui_sack = 1
postMissionAdmin()
check(told[2] == "lost retreated campaign" and #told == 2, "the Campaign: " .. table.concat(told, ", "))
check(disk["saveMNB3.lua"].mod_save_example_mod == nil, "its save was written before")
E.tick()
check(told[3] == "end campaign", "then its end")

-- Trench mode as before too.
told = {}
player = { name = "trench", gameType = 1, mnb2SubGame = 8, mnb2Miss = 2, gameState = 0, ribs = {}, deployedTroops = {} }
E.tick()
local saved_before
local save = ProfileStore.save
ProfileStore.save = function(...) if #told == 1 then saved_before = true end return save(...) end
player.ui_squadLostFade = 300
postMissionAdmin()
check(saved_before and told[2] == "won held campaign" and #told == 2, "told after the save: " .. table.concat(told, ", "))
done()
"#,
    );
}

/// QM.Save: values kept and copied, what a save cannot keep refused with the mod's name, a
/// round trip through the game's own save writer (ser.lua), and the save stamp listing each
/// mod's data under the mod.
#[test]
fn mod_save() {
    let ser = qm_schema::dev_decompile!().join("includes/ser.lua");
    if !ser.is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let payload = crate::patch::loader::STEAM_SAFETY_PAYLOAD;
    let at = payload.find("_G.__qm_stamp_save = function(p)").unwrap();
    let stamp = &payload[at..];
    let stamp = &stamp[..stamp.find("\nend\n").unwrap() + 5];
    let body = r#"
local loadstr = loadstring or load
--RUNTIMES--
local S = QM.Save
local function fails(f, ...)
  local ok, err = pcall(f, ...)
  return not ok and tostring(err) or nil
end
check(S.set("ir", "cash", 1) == false and S.get("ir", "cash") == nil, "no game yet: nothing kept")
player = { rank = 3 }
check(S.set("ir", "cash", 120) and S.get("ir", "cash") == 120, "a number")
S.set("ir", "intel", { chain = { 1, 2, 3 }, seen = { mosul = true }, name = "Hamza" })
local got = S.get("ir", "intel")
check(got.chain[3] == 3 and got.seen.mosul == true and got.name == "Hamza", "a nested table")
got.chain[1] = 99
check(S.get("ir", "intel").chain[1] == 1, "get gives a copy")
S.set("ir", "won", false)
check(S.get("ir", "won") == false and S.get("ir", "lost") == nil, "false is false: " .. tostring(S.get("ir", "won")))
local mine = { 5 }
S.set("ir", "list", mine)
mine[1] = 6
check(S.get("ir", "list")[1] == 5, "set keeps a copy")
check(player.mod_save_ir.cash == 120 and player.mod_save_ir.list[1] == 5, "under mod_save_<id>")
local e = fails(S.set, "ir", "f", print)
check(e and e:find("QM.Save (ir)", 1, true) and e:find("function", 1, true), "a function: " .. tostring(e))
e = fails(S.set, "ir", "deep", { a = { b = coroutine.create(print) } })
check(e and e:find("deep.a.b", 1, true) and e:find("thread", 1, true), "where inside: " .. tostring(e))
local loop = {} loop.me = loop
e = fails(S.set, "ir", "loop", loop)
check(e and e:find("loop", 1, true), "a loop: " .. tostring(e))
e = fails(S.set, "ir", "k", { [true] = 1 })
check(e and e:find("boolean", 1, true), "a boolean key: " .. tostring(e))
check(fails(S.set, "IR", "x", 1), "an id with capitals")
check(fails(S.get, "ir", {}), "a table key")
check(player.mod_save_ir.f == nil and player.mod_save_ir.deep == nil, "a refused value leaves nothing")
S.set("other_mod", "n", 1)
local all = S.all("ir")
check(all.cash == 120 and all.n == nil, "all: the mod's own")
S.set("other_mod", "n", nil)
check(player.mod_save_other_mod == nil, "the last key gone, the field goes")
-- Through the game's save writer and back, as a save and a load do.
local ser = dofile([[SER]])
local text = ser(player)
player = loadstr(text)()
check(player.rank == 3 and S.get("ir", "cash") == 120 and S.get("ir", "intel").chain[2] == 2
  and S.get("ir", "intel").seen.mosul == true, "a round trip through ser.lua")
-- The save stamp lists each mod's data as a field of the mod's.
local info = { stamp = { profile_id = "p", mods = { ir = "1.0.0" }, fields = { ir = { "irCash" } } } }
local function __qm_get_save_info() return info end
local function __qm_deep_copy(v)
  if type(v) ~= "table" then return v end
  local o = {}
  for k, x in pairs(v) do o[k] = __qm_deep_copy(x) end
  return o
end
STAMP
S.set("gone_mod", "x", 1)
__qm_stamp_save(player)
local f = player._qm_meta.fields
check(f.ir[1] == "irCash" and f.ir[2] == "mod_save_ir" and #f.ir == 2, "added to the mod's fields")
check(f.gone_mod[1] == "mod_save_gone_mod", "a mod not in the profile: its data still listed")
__qm_stamp_save(player)
check(#player._qm_meta.fields.ir == 2, "listed once")
S.clear("ir")
check(player.mod_save_ir == nil and S.get("ir", "cash") == nil, "clear")
-- The player's own resets make the career anew in the same table; nothing else takes the values.
function newProfile() player.rank = 1 end
local written
function op_resetCampaingButton() newProfile() written = player.mod_save_ir end
op_resetBothButton, debugReset = op_resetCampaingButton, op_resetCampaingButton
S.install()
for _, name in ipairs({ "op_resetCampaingButton", "op_resetBothButton", "debugReset" }) do
  player = { rank = 9, bank = 3 }
  S.set("ir", "cash", 7)
  written = "not run"
  _G[name]()
  check(written == nil and S.get("ir", "cash") == nil and player.bank == 3, name .. " starts without them")
end
S.set("ir", "cash", 7)
newProfile()
check(S.get("ir", "cash") == 7, "a new profile the player did not ask for keeps them")
done()
"#
    .replace("SER", &ser.display().to_string())
    .replace("STAMP", stamp);
    run(&["save_runtime.lua"], &body);
}

/// QM.Ribbons: given with the game's announcement, kept out of player.ribs in every write through
/// the game's own save writer and back when the save is read, a placeholder when the mod is gone,
/// kept through a reset, taken away.
#[test]
fn ribbons() {
    let includes = qm_schema::dev_decompile!().join("includes");
    let (ser, persistence) = (
        includes.join("ser.lua"),
        includes.join("particlePersistence.lua"),
    );
    if !ser.is_file() || !persistence.is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let body = r#"
package.loaded["includes/ser"] = dofile([[SER]])
love = { graphics = { newImage = function(x) return { file = type(x) == "string" and x or "made" } end },
  image = { newImageData = function() return { mapPixel = function() end } end } }
player = { ribs = { 1, 18 } }
ribName_1 = "Combat"
local told = {}
function announceRibbon(n) told[#told + 1] = n end
--RUNTIMES--
local R = QM.Ribbons
local serialize = require "includes/ser"
local loadstring = loadstring or load
R.define("example_mod:medal", { name = "Example Medal", text = "Won it.", image = "medal.png" })
check(R.give("example_mod:medal") == true and R.has("example_mod:medal"), "given")
local n = player.ribs[3]
check(n == 5001 and rib5001.file == "medal.png" and ribName_5001 == "Example Medal" and ribDesc_5001 == "Won it.", "the game's globals")
check(told[1] == 5001, "announced as the game announces its own")
check(R.give("example_mod:medal") == false and #player.ribs == 3, "once")
check(R.give("example_mod:nothing") == false, "an unknown ribbon is refused")
R.define("example_mod:star", { name = "Star", image = "example_mod_star" })   -- before the image is in
example_mod_star = { file = "assets/sprites/example_mod_star.png", getWidth = function() return 75 end }
check(R.give("example_mod:star") and _G["rib" .. R.idToNum["example_mod:star"]] == example_mod_star,
  "an image by its game name, looked up when shown")
R.take("example_mod:star")
local logged, realPrint = {}, print
print = function(s) logged[#logged + 1] = tostring(s) end
R.define("example_mod:typo", { name = "Typo", image = "example_mod_no_such" })
R.give("example_mod:typo")
local waited = #logged
QM.Events.emit("game_loaded", "saveMNB3.lua")
print = realPrint
check(waited == 0, "a name not in yet: no warning while it may still come")
check(logged[1] and logged[1]:find("no game image named example_mod_no_such", 1, true), "still missing once a save is in: one line")
R.take("example_mod:typo")

local text = serialize(player)
check(not text:find("5001") and text:find("example_mod:medal"), "the save has the id, not the number")
check(#player.ribs == 3 and player.ribs[3] == 5001, "and the game still has it after the write")
player = loadstring(text)()
check(#player.ribs == 2 and player.ribs[2] == 18, "read back: the game's ribbons only")
QM.Events.emit("game_loaded", "saveMNB3.lua")
check(player.ribs[3] == 5001 and R.has("example_mod:medal"), "and the mod's back once the save is in play")

player.qm_ribbons[#player.qm_ribbons + 1] = { id = "other_mod:star", name = "Old Star", text = "From a removed mod." }
R.restore(player)
local old = R.idToNum["other_mod:star"]
check(player.ribs[4] == old and _G["rib" .. old].file == "made" and _G["ribName_" .. old] == "Old Star", "a removed mod's ribbon: a placeholder under its saved name")

player.ribs = { 61 }
player = loadstring(serialize(player))()
R.restore(player)
check(#player.ribs == 3 and R.has("example_mod:medal"), "kept through a reset that cleared the game's list")
check(R.take("example_mod:medal") and not R.has("example_mod:medal") and #player.qm_ribbons == 1, "taken away")
check(not serialize(player):find("example_mod:medal"), "and gone from the save")
-- The game writes a copy that shares the player's lists.
R.give("example_mod:medal")
local count = #player.ribs
local copy = {}
for k, v in pairs(player) do copy[k] = v end
text = serialize(copy)
check(not text:find("5001") and text:find("example_mod:medal") and #player.ribs == count and R.has("example_mod:medal"), "a copy of the player: the id, and the player's list whole")
-- A save that holds a number (written before the copy was handled): it goes, the ribbon stays.
player = loadstring(text)()
player.ribs[#player.ribs + 1] = 5077
QM.Events.emit("game_loaded", "saveMNB3.lua")
local stale = false
for _, v in ipairs(player.ribs) do if v == 5077 then stale = true end end
check(not stale and R.has("example_mod:medal"), "a number of an earlier session goes")
check(serialize({ 5002 }):find("5002"), "another table is written as it is")

-- The game writes a deep copy (particlePersistence.lua) and passes a Classic battle's ribbons
-- to the Campaign by their numbers: it reads the Campaign, adds them, writes it and plays it.
local snapshot = dofile([[PERSISTENCE]]).snapshot
local function count_medals()
  local c = 0
  for _, v in ipairs(player.ribs) do if v == R.idToNum["example_mod:medal"] then c = c + 1 end end
  return c
end
player = { ribs = { 1 } }
player.ribs[2] = R.idToNum["example_mod:medal"]
text = serialize((snapshot(player)))
check(not text:find("5001") and text:find("example_mod:medal"), "passed on: written by id")
QM.Events.emit("game_loaded", "saveMNB3.lua")
check(R.has("example_mod:medal") and count_medals() == 1, "passed on: still there once the Campaign is in play")
check(serialize((snapshot(player))):find("example_mod:medal"), "passed on: and in the next save")
-- A Campaign reset empties the list and writes the save.
player.ribs = {}
serialize((snapshot(player)))
check(R.has("example_mod:medal") and count_medals() == 1, "a reset: had at once, without reading the save")
told = {}
check(R.give("example_mod:medal") == false and #told == 0, "a reset: not announced a second time")
done()
"#
    .replace("PERSISTENCE", &persistence.display().to_string())
    .replace("SER", &ser.display().to_string());
    run(&["events_runtime.lua", "ribbons_runtime.lua"], &body);
}

/// QM.Map variants: [sprites] variants from qm.toml (through QM.Data, files loaded, a missing one
/// left out) and set_variants, picked once per object by weight against the game's own image,
/// by where in a Campaign (anywhere outside one), kept on the object; a destroyed image left by
/// the game's destruction; a building's floor and roof; a tree and its stump; a variant drawn in
/// its game image's place; a save without the mod draws the game's.
#[test]
fn map_variants() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "map_runtime.lua",
        ],
        r#"
R = 0.5
love = { math = { random = function(n) if n then return 1 end return R end } }
function randNbr(n) return 1 end
car, car_destroyed, crate2_destroyed, tree3, tree_destroyed = {"car"}, {"car wreck"}, {"debris"}, {"tree3"}, {"stump"}
germanBuilding_floor, germanBuilding_roof, germanBuilding_destroyed = {"floor"}, {"roof"}, {"ruin"}
bunker2a_floor, bunker2a_roof = {"bunker floor"}, {"bunker roof"}
player = { gameState = 1, gameType = 0, gainz = 3, placeables = {}, deco = {}, buildings = {}, rocks = {}, forest = {}, groundType = {} }
function deleteRelatedCover() end
-- The game's destruction: a car leaves its wreck, a tree its stump.
function destruction(x, y, radius)
  for i = #player.placeables, 1, -1 do
    local p = player.placeables[i]
    if math.abs(p.x - x) < radius and math.abs(p.y - y) < radius then
      player.deco[#player.deco + 1] = { name = "car_destroyed", x = p.x, y = p.y, size = 10, rotation = 0 }
      table.remove(player.placeables, i)
    end
  end
  for i = #player.forest, 1, -1 do
    local t = player.forest[i]
    if math.abs(t.x - x) < radius and math.abs(t.y - y) < radius then
      player.deco[#player.deco + 1] = { name = "tree_destroyed", x = t.x, y = t.y, size = t.size, rotation = 1 }
      table.remove(player.forest, i)
    end
  end
  -- A building leaves <name>_destroyed; a bunker2a is rebuilt as the next stage, leaving none.
  for i = #player.buildings, 1, -1 do
    local b = player.buildings[i]
    if math.abs(b.x - x) < radius and math.abs(b.y - y) < radius then
      if b.name ~= "bunker2a" then player.deco[#player.deco + 1] = { name = b.name .. "_destroyed", x = b.x, y = b.y, size = 10, rotation = 0 } end
      table.remove(player.buildings, i)
    end
  end
end
local files = { ["C:/m/sedan.png"] = { "sedan" }, ["C:/m/van.png"] = { "van" }, ["C:/m/burnt.png"] = { "burnt" } }
QM = { Sprites = { matchSize = function(img, base) img.like = base end } }
--RUNTIMES--
QM.Data.image = function(path) return files[path] end
local M = QM.Map
check(M.any_variants == false, "none yet")

-- qm.toml: [sprites.car] variants, through the mod's data.
QM.Data.apply("m", { map = { variants = { car = { weight = 1, list = {
  { image_file = "C:/m/sedan.png", image_key = "m:sedan.png", destroyed_file = "C:/m/burnt.png", destroyed_key = "m:burnt.png", weight = 1 },
  { image_file = "C:/m/van.png", image_key = "m:van.png", weight = 3, where = { steps = { 1, 5 } } },
  { image_file = "C:/m/gone.png", image_key = "m:gone.png" },
} } } } })
local set = M.variants.car
check(set and set.weight == 1 and #set.list == 2, "two variants, the missing file left out")
check(set.list[1].art == "qmmap:m:sedan.png" and rawget(_G, "qmmap:m:sedan.png") == files["C:/m/sedan.png"], "kept under its key")
check(files["C:/m/sedan.png"].like == car and files["C:/m/burnt.png"].like == car_destroyed, "sized like the game's car and wreck")

-- Weights: 1 (the game's) + 1 (sedan) + 3 (van) at step 3.
local function car_at(x, r)
  R = r
  local c = { name = "car", x = x, y = 100, size = 10, rotation = 0 }
  player.placeables[#player.placeables + 1] = c
  return c, M.img(c)
end
local a, ia = car_at(100, 0.1)
check(ia == car and a.qmPick == true and a.qmArt == nil, "the game's own: " .. tostring(ia[1]))
local b, ib = car_at(200, 0.3)
check(ib == files["C:/m/sedan.png"] and b.qmArt == "qmmap:m:sedan.png" and b.qmDestroyed == "qmmap:m:burnt.png", "the sedan")
local c, ic = car_at(300, 0.9)
check(ic == files["C:/m/van.png"] and c.qmDestroyed == nil, "the van")
R = 0.1
check(M.img(c) == files["C:/m/van.png"] and M.img(a) == car, "picked once and kept")

-- Where: past step 5 the van is out (1 + 1).
player.gainz = 8
local d, id = car_at(400, 0.9)
check(id == files["C:/m/sedan.png"], "where by step: the sedan")
-- Outside a Campaign a where block holds anywhere.
player.gameType = 1
local e, ie = car_at(500, 0.9)
check(ie == files["C:/m/van.png"], "outside a Campaign: the van")
player.gameType = 0

-- The game destroys the sedan: its own wreck on the game's.
destruction(200, 100, 10)
local w = player.deco[#player.deco]
check(w.name == "car_destroyed" and w.qmArt == "qmmap:m:burnt.png" and M.img(w) == files["C:/m/burnt.png"], "its own wreck")
-- The van leaves the game's.
destruction(300, 100, 10)
w = player.deco[#player.deco]
check(w.qmArt == nil and M.img(w) == car_destroyed, "the game's wreck")

-- A save without the mod: the game's car; with it again, the sedan.
rawset(_G, "qmmap:m:sedan.png", nil)
check(M.img(d) == car, "without the mod: the game's car")
rawset(_G, "qmmap:m:sedan.png", files["C:/m/sedan.png"])
check(M.img(d) == files["C:/m/sedan.png"], "with it: the sedan")
-- An object from a save with the game's pick keeps it.
local old = { name = "car", x = 1, y = 1, qmPick = true }
R = 0.9
check(M.img(old) == car and old.qmArt == nil, "a save's pick kept")

-- A building: its floor and roof, the fortified floor the game's.
local fl, rf, ruin = { "my floor" }, { "my roof" }, { "my ruin" }
check(M.set_variants("germanBuilding", { { floor = fl, floor_key = "m:floor.png", roof = rf, roof_key = "m:roof.png",
  destroyed = ruin, destroyed_key = "m:ruin.png" } }, nil, "m") == 1, "a building's variant")
check(fl.like == germanBuilding_floor and rf.like == germanBuilding_roof and ruin.like == germanBuilding_destroyed, "sized like the game's floor, roof and ruin")
local bld = { name = "germanBuilding", x = 0, y = 0 }
check(M.part(bld, "_floor") == fl and M.part(bld, "_roof") == rf and bld.qmArt == "qmmap:m:floor.png", "drawn with its floor and roof")
rawset(_G, "qmmap:m:floor.png_floor", nil)
check(M.part(bld, "_floor") == germanBuilding_floor and M.part(bld, "_roof") == rf, "a part not loaded: the game's")
-- Destroyed: its own ruin on the game's.
local hit = { name = "germanBuilding", x = 1500, y = 1500 }
player.buildings[#player.buildings + 1] = hit
M.part(hit, "_floor")
check(hit.qmArt == "qmmap:m:floor.png" and hit.qmDestroyed == "qmmap:m:ruin.png", "picked with its ruin")
local nd = #player.deco
destruction(1500, 1500, 10)
w = player.deco[#player.deco]
check(#player.deco == nd + 1 and w.name == "germanBuilding_destroyed" and w.qmArt == "qmmap:m:ruin.png" and M.img(w) == ruin, "its own ruin")
-- A bunker the game rebuilds as its next stage: no ruin laid.
M.set_variants("bunker2a", { { floor = fl, floor_key = "m:bunker.png", destroyed = ruin, destroyed_key = "m:ruin.png" } }, nil, "m")
local bk = { name = "bunker2a", x = 1700, y = 1700 }
player.buildings[#player.buildings + 1] = bk
M.part(bk, "_floor")
nd = #player.deco
destruction(1700, 1700, 10)
check(bk.qmDestroyed and #player.deco == nd, "a bunker's next stage: nothing laid")
local plain = { name = "cityBlock", x = 0, y = 0 }
cityBlock_floor = { "city floor" }
check(M.part(plain, "_floor") == cityBlock_floor and plain.qmPick == nil, "a building without variants")

-- A tree and its stump.
local palm, stump = { "palm" }, { "palm stump" }
M.set_variants("tree3", { { image = palm, image_key = "m:palm.png", destroyed = stump, destroyed_key = "m:stump.png" } }, 0, "m")
check(stump.like == tree_destroyed, "a stump sized like the game's")
local t = { type = 3, x = 700, y = 700, size = 10, rotation = 0 }
player.forest[1] = t
check(M.tree(t) == palm and t.qmDestroyed == "qmmap:m:stump.png", "a palm")
local t5 = { type = 5, x = 0, y = 0 }
tree5 = { "tree5" }
check(M.tree(t5) == tree5, "another tree: the game's")
destruction(700, 700, 10)
w = player.deco[#player.deco]
check(w.name == "tree_destroyed" and w.qmArt == "qmmap:m:stump.png" and M.img(w) == stump, "its stump")

-- A variant is drawn in its game image's place: the tractor turned by its [sprites] rule turns
-- its variants with it; an image a place list puts down keeps its own.
local turn = { rotate = 90, draw_size = { 124, 200 } }
QM.Sprites.transformOf = function(img) return img.tf end
QM.Sprites.setTransform = function(img, tf) img.tf = tf end
tractor = { "tractor", tf = turn }
local red = { "red tractor" }
M.set_variants("tractor", { { image = red, image_key = "m:red.png" } }, 0, "m")
local tr = { name = "tractor", x = 0, y = 0 }
check(M.img(tr) == red and red.tf == turn, "the red tractor turned as the game's tractor")
local own = { "humvee" }
M.image_name(own, "m:humvee.png", "tractor")
local put = { name = "tractor", x = 5, y = 5, qmArt = "qmmap:m:humvee.png" }
check(M.img(put) == own and own.tf == nil, "a placed object's own image keeps its place")

-- Bad lists are left alone.
check(M.set_variants(nil, {}) == 0 and M.set_variants("car", "x") == 0, "bad calls")
done()
"#,
    );
}

/// Objectives: each kind met and failed, the XP they pay at the end of the battle, a
/// condition's objective begun as its battle starts, and the escort steered by the game's
/// movement orders.
#[test]
fn objectives() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "map_runtime.lua",
            "abilities_runtime.lua",
            "conditions_runtime.lua",
            "objectives_runtime.lua",
        ],
        r#"
love = { math = { random = function(n) if n then return 1 end return 0.5 end } }
function randNbr(n) return 1 end
lines = {}
function anounceStuff(t) lines[#lines + 1] = t end
function alliedFrontLine() return 800 end
function deleteRelatedCover() end
function createAlliedSoldier(d) d.faction = "allied" d.health = 100 d.dead = 0 d.weapon = {} end
function createLootByName(name, x, y) player.lootables[#player.lootables + 1] = { name = name, x = x, y = y, life = 60 } end
function soldierAI(d) d.targetx, d.targety = 0, 0 end
function vehicleUpdate(dt) for _, v in ipairs(player.deployedVehicles) do v.targetx = -1000 end end
function postMissionAdmin()
  if (player.bcModSupply or 0) > 0 then for _, d in ipairs(player.deployedTroops) do d.supplyBox = 0 end end
  return QM.Objectives.xp(100)
end
car = { "car" }
player = { gameState = 0, gameType = 0, missionTime = 0, placeables = {}, deco = {}, buildings = {}, rocks = {},
  forest = {}, groundType = {}, deployedTroops = {}, deployedVehicles = {}, lootables = {}, endLine = 3000 }
--RUNTIMES--
local O = QM.Objectives
local E = QM.Events
local seen = {}
E.on("objective_met", function(id, kind) seen[#seen + 1] = "met " .. id .. " " .. kind end)
E.on("objective_failed", function(id, kind) seen[#seen + 1] = "failed " .. id .. " " .. kind end)
local function guy(x, y, side) local d = { x = x, y = y, faction = side or "allied", health = 100, dead = 0, playerControlled = side == "axis" and 0 or 1 }
  player.deployedTroops[#player.deployedTroops + 1] = d return d end
local function step(s) player.missionTime = player.missionTime + s O.check() end
local function fresh() player.qmObjectives = nil player.deployedTroops = {} player.missionTime = 0 O.last = nil seen = {} end
local function st(id) return O.get(id).state end

-- reach: met by a soldier of the squad in the radius; failed when the minutes run out.
fresh()
O.begin({ kind = "reach", target = { 1000, 400 }, minutes = 1, title = "LINK UP" }, "a")
O.begin({ kind = "reach", target = { 1000, 400 }, minutes = 1 }, "b")
check(#O.list() == 1 + 1, "two begun")
check(O.begin({ kind = "reach", target = { 0, 0 } }, "a") == O.get("a") and #O.list() == 2, "again: the same one")
local d = guy(100, 400)
step(10)
check(st("a") == "active", "not there yet")
d.x = 950
O.get("b").x = 5000
step(10)
check(st("a") == "met" and lines[#lines] == "Objective met: LINK UP", "reach met: " .. tostring(lines[#lines]))
step(50)
check(st("b") == "failed" and seen[#seen] == "failed b reach", "reach failed in time: " .. tostring(seen[#seen]))
check(O.get("a").state == "met", "a met one stays met")

-- hold: the squad there with no enemy, for seconds in all.
fresh()
O.begin({ kind = "hold", target = { 500, 500 }, seconds = 20 }, "h")
guy(500, 500)
local foe = guy(520, 500, "axis")
step(1) step(15)
check(st("h") == "active" and O.get("h").held == 0, "no hold with an enemy there")
foe.health = 0
step(10)
check(st("h") == "active" and O.get("h").held == 10, "held 10")
step(10)
check(st("h") == "met", "hold met")
fresh()
O.begin({ kind = "hold", target = { 500, 500 }, seconds = 20, minutes = 0.5 }, "h2")
step(1) step(30)
check(st("h2") == "failed", "hold failed: no one there in time")

-- clear: no enemy for seconds on end.
fresh()
O.begin({ kind = "clear", target = { 500, 500 }, seconds = 10, minutes = 1 }, "c")
local f2 = guy(500, 500, "axis")
step(1) step(5)
check(O.get("c").held == 0, "an enemy there")
f2.health = 0
step(5)
f2.health = 100
step(5)
check(O.get("c").held == 0 and st("c") == "active", "clear starts again")
f2.health = 0
step(5) step(5)
check(st("c") == "met", "clear met")
fresh()
O.begin({ kind = "clear", target = { 500, 500 }, seconds = 10, minutes = 1 }, "c2")
guy(500, 500, "axis")
step(1) step(60)
check(st("c2") == "failed", "clear failed")

-- destroy: the target object put down and marked; met when it is gone.
fresh()
local s = O.begin({ kind = "destroy", target = { object = "car", at = { 1200, 300 } } }, "w")
local mark = player.placeables[#player.placeables]
check(s.mark and mark and mark.qmObjective == "objective:w" and mark.x == 1200 and mark.qmPlaced == "objective:w", "the marker")
step(1)
check(st("w") == "active", "standing")
table.remove(player.placeables)
step(1)
check(st("w") == "met", "destroy met")
fresh()
O.begin({ kind = "destroy", target = { object = "car", at = { 1300, 300 } }, minutes = 1 }, "w2")
step(1) step(60)
check(st("w2") == "failed", "destroy failed")
-- A bunker rebuilt as its next stage is still the mark.
fresh()
local b = { name = "bunker2a", x = 50, y = 60, qmObjective = "objective:bk" }
player.buildings[#player.buildings + 1] = b
O.begin({ kind = "destroy", target = { object = "bunker", at = { 50, 60 } } }, "bk")
check(O.get("bk").mx == 50, "found its mark: " .. tostring(O.get("bk").mx))
table.remove(player.buildings)
player.buildings[#player.buildings + 1] = { name = "bunker2b", x = 50, y = 60 }
step(1)
check(st("bk") == "active" and player.buildings[#player.buildings].qmObjective == "objective:bk", "the next stage")
table.remove(player.buildings)
step(1)
check(st("bk") == "met", "the bunker down")

-- carry: the game's crate, carried to the target; with none, to the end of a battle won.
fresh()
player.lootables = {}
O.begin({ kind = "carry", from = { 100, 300 }, target = { 1500, 300 } }, "k")
local crate = player.lootables[1]
check(crate and crate.name == "loot_supplyBox" and crate.x == 100 and crate.life == 999, "the crate laid")
local c = guy(1500, 300)
step(1)
check(st("k") == "active", "not carried")
c.supplyBox = 1
step(1)
check(st("k") == "met", "carry met")
check(c.supplyBox == 0, "the crate is delivered")
O.begin({ kind = "carry", from = { 100, 300 }, target = { 1500, 300 } }, "k1")
step(1)
check(st("k1") == "active", "the next carry is not met with the last one's crate")
c.supplyBox, player.bcModSupply = 1, 1
step(1)
check(st("k1") == "met" and c.supplyBox == 1, "the game's supply run keeps its crate")
player.bcModSupply = nil
fresh()
O.begin({ kind = "carry" }, "k2")
check(O.get("k2").x == nil, "carried to the end")
local carrier = guy(2000, 300)
carrier.supplyBox = 1
player.ui_mapReset = 1
check(O.xp(100) == 200, "won with the crate: x2")
fresh()
O.begin({ kind = "carry" }, "k3")
player.ui_mapReset = 1
check(O.xp(100) == 0, "won without it: none")
-- With the game's supply run, which takes the crates before the XP is asked for.
fresh()
O.begin({ kind = "carry" }, "k4")
player.ui_mapReset, player.bcModSupply = 1, 1
guy(2000, 300).supplyBox = 1
check(postMissionAdmin() == 200, "won with the crate beside the supply run: x2")
player.bcModSupply = nil

-- timer: the battle won in the minutes.
fresh()
O.begin({ kind = "timer", minutes = 20 }, "t")
step(60)
player.ui_mapReset = 1
check(O.xp(1000) == 2000 and seen[#seen] == "met t timer", "timer met")
fresh()
O.begin({ kind = "timer", minutes = 1, reward = 3, fail = 0.5 }, "t2")
step(1) step(61)
check(st("t2") == "failed", "timer failed")
check(O.xp(1000) == 500 and player.qmObjectives == nil, "fail multiplies; the list is done")
fresh()
O.begin({ kind = "timer", minutes = 5 }, "t3")
player.ui_mapReset = 0
player.ui_squadLostFade = 300
check(O.xp(1000) == 0, "the squad lost: failed")
player.ui_squadLostFade = 0

-- escort: a soldier made at from, steered to the target, failed if it dies.
fresh()
O.begin({ kind = "escort", from = { 100, 200 }, target = { 1400, 600 }, name = "the wounded" }, "e")
local esc = player.deployedTroops[#player.deployedTroops]
check(esc and esc.qmEscort == "objective:e" and esc.name == "the wounded" and esc.playerControlled == 0 and esc.npc == 1 and esc.x == 100, "the escort made")
soldierAI(esc)
check(esc.targetx == 900 and esc.targety == 600, "steered: no more than 100 ahead of the front: " .. tostring(esc.targetx))
step(1)
check(st("e") == "active", "on the way")
esc.x, esc.y = 1400, 600
step(1)
check(st("e") == "met", "escort met")
fresh()
O.begin({ kind = "escort", from = { 100, 200 }, target = { 1400, 600 } }, "e2")
esc = player.deployedTroops[#player.deployedTroops]
esc.health = 0
step(1)
check(st("e2") == "failed", "escort died")
-- A vehicle escort.
QM.Vehicles = { spawn = function(tag, x, y) local v = { tag = tag, x = x, y = y, operationalTimer = 0, health = 100, dead = 0 } player.deployedVehicles[#player.deployedVehicles + 1] = v return v end }
fresh()
O.begin({ kind = "escort", vehicle = "deuce", target = { 300, 100 } }, "e3")
local v = player.deployedVehicles[#player.deployedVehicles]
vehicleUpdate(0.1)
check(v.qmEscort == "objective:e3" and v.targetx == 300 and v.targety == 100 and v.operationalTimer == 600, "a vehicle steered")
v.x, v.y = 300, 100
step(1)
check(st("e3") == "met", "vehicle escort met")

-- Lua's own: complete and fail.
fresh()
O.begin({ kind = "reach", target = { 0, 0 }, met_text = "Done!" }, "l1")
O.begin({ kind = "reach", target = { 0, 0 }, failed_text = "Lost!" }, "l2")
check(O.complete("l1") and O.fail("l2") and lines[#lines - 1] == "Done!" and lines[#lines] == "Lost!", "own lines")
check(not O.complete("nope"), "no such objective")
check(O.xp(100) == 0, "x2 and x0")
check(O.begin({ kind = "dance" }, "x") == nil, "a bad kind")

-- Through the hook, a failure leaves the XP as it was.
check(__qm_objective_xp(70) == 70, "no objectives: the same")

-- A condition's objective begins as its battle starts, with the condition's title.
fresh()
player.bc = { { id = 1 }, { id = 2 }, { id = 3 } }
local C = QM.Conditions
C.define("m:hold_corner", { title = "HOLD THE CORNER", weight = 1, objective = { kind = "hold", target = { 10, 10 }, seconds = 5, text = "Hold it" } })
local n = C.number("m:hold_corner")
player.bc[1] = { id = n }
C.start()
local h = O.get("m:hold_corner")
check(h and h.kind == "hold" and h.title == "HOLD THE CORNER" and lines[#lines] == "Hold it", "begun with the battle")
C.start()
check(#O.list() == 1, "once a battle")
E.tick()
check(#O.list() == 1, "battle_start again: still one")
player.gameState = 1
E.tick()
check(player.qmObjectives == nil, "battle_end: done")
-- A save written mid-battle loads into the menus: its objectives are dropped.
player.qmObjectives = { { id = "q", kind = "escort", state = "active" } }
E.emit("game_loaded")
check(player.qmObjectives == nil, "loaded outside a battle: none")
done()
"#,
    );
}

/// Wave tables: the enemy's units made by the game's own makers, Classic waves added to and
/// replaced (soldiers, vehicles), chance, the Campaign's battle filled and topped up, a
/// faction's entries first.
#[test]
fn wave_tables() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "waves_runtime.lua",
        ],
        r#"
love = { math = { random = function(n) if n then return 1 end return 0.5 end } }
function randNbr(n) return 1 end
function alliedFrontLine() return 1000 end
function spawnAxisTroops(x, y, spec)
  player.deployedTroops[#player.deployedTroops + 1] = { x = x, y = y, faction = "axis", tag = "axis",
    name = "Wehrmacht soldier", health = 50, dead = 0, weapon = { tag = "k98" }, skill = 6, detectRange = 1000 }
end
function officify(d) if d.tag == "axis" then d.tag = "officer" d.name = "German Officer" d.germRank = 1 end end
function volksify(d) if d.tag == "axis" then d.tag = "volks" d.name = "VolksSturm soldier" end end
function feldefy(d) d.tag = "feld" d.health = d.health + 100 end
function luftefy(d) d.tag = "luft" end
function jagerify(d) if d.tag == "axis" then d.tag = "jager" end end
function grenify(d) if d.tag == "axis" then d.tag = "vg" end end
local function group(tag, name) return function(x, y, n)
  for _, d in ipairs(player.deployedTroops) do
    if d.faction == "axis" and d.tag == "axis" and n > 0 then n = n - 1 d.tag = tag d.name = name d.x, d.y = x, y end
  end
end end
createSS = group("ss", "SS soldier")
createFJs = group("fj", "Fallschirmjager soldier")
function createAxisCrew(x, y) spawnAxisTroops(x, y, "") player.deployedTroops[#player.deployedTroops].tag = "crew" end
function weaponCreator(w, tag) w.tag = tag end
-- The game's wave, with the two hooks waves.rs puts in it.
function spawnMNB2Wave()
  local nbr = 3
  if __qm_wave_troops then nbr = __qm_wave_troops(nbr) end
  for o = 1, nbr do spawnAxisTroops(1750, 100, "") player.deployedTroops[#player.deployedTroops].game = true end
  if (not __qm_wave_vehicles or __qm_wave_vehicles()) and (true) then
    player.deployedVehicles[#player.deployedVehicles + 1] = { tag = "panzer4", game = true, health = 100 }
  end
  player.currentWave = player.currentWave + 1
end
function resetEnemies()
  for i = 1, 30 - #player.deployedTroops do spawnAxisTroops(5000, 100, "") player.deployedTroops[#player.deployedTroops].game = true end
end
replenishEnemies = resetEnemies
-- The game's start of a Campaign battle: a fresh field is emptied, vehicles too, once the enemy is on it.
function mapReset() player.deployedVehicles = { { tag = "pak38", game = true, health = 100 } } end
function menu_goButton()
  if player.ui_mapReset == 1 then resetEnemies() mapReset() else replenishEnemies() end
end
player = { gameState = 0, gameType = 1, currentWave = 0, gainz = 1, deployedTroops = {}, deployedVehicles = {} }
--RUNTIMES--
QM.Vehicles = { spawn = function(tag, x, y)
  local v = { tag = tag, health = 100, dead = 0, x = x, y = y }
  player.deployedVehicles[#player.deployedVehicles + 1] = v
  return v
end }
local M = QM.Waves
local function count(f) local n = 0 for _, d in ipairs(player.deployedTroops) do if f(d) then n = n + 1 end end return n end
local function tagged(t) return count(function(d) return d.tag == t end) end
local function game() return count(function(d) return d.game end) end
local function vcount(t) local n = 0 for _, v in ipairs(player.deployedVehicles) do if v.tag == t then n = n + 1 end end return n end

-- Each unit, by the game's own maker; createSS and createFJs change only the new soldier.
local other = { tag = "axis", faction = "axis", health = 50, weapon = {} }
player.deployedTroops = { other }
for unit, tag in pairs(M.UNITS) do
  local d = M.soldier(unit, 100, 200)
  check(d ~= nil and d.tag == tag, unit .. " -> " .. tostring(d and d.tag))
end
check(other.tag == "axis", "the other soldier is left as it was")
local s = M.soldier("ss", 100, 200)
check(s.name == "SS soldier" and s.x == 100 and s.y == 200, "an SS soldier, by createSS")
check(M.soldier("feld", 1, 2).health == 150, "a Feldgendarm, by feldefy")
local g = M.soldier("base", 1, 2, "gunner")
check(g.spec == "gunner" and g.weapon.tag == "mg42" and g.tag == "axis", "a gunner: " .. tostring(g.weapon.tag))
local sn = M.soldier("fj", 1, 2, "sniper", "g43")
check(sn.spec == "sniper" and sn.weapon.tag == "g43" and sn.detectRange == 3000 and sn.skill == 16, "a sniper with its own weapon")
check(M.soldier("nope", 1, 2) == nil, "no such unit")
local roll = spawnAxisTroops
spawnAxisTroops = function(x, y, spec) roll(x, y, spec) local d = player.deployedTroops[#player.deployedTroops] d.tag = "officer" d.name = "German Officer" end
check(M.soldier("base", 1, 2).tag == "axis" and M.soldier("volks", 1, 2).tag == "volks", "the game's own officer roll makes a plain soldier first")
spawnAxisTroops = roll

-- Classic.
player.deployedTroops, player.deployedVehicles = {}, {}
QM.Data.apply("example_mod", { waves = {
  { wave = { 2, 3 }, units = { { unit = "ss", count = 2 } } },
  { wave = 3, mode = "replace", units = { { unit = "fj", count = { 1, 1 } } } },
  { wave = 4, mode = "replace", vehicles = { { tag = "tiger", count = 2 } } },
  { units = { { unit = "volks" } } },
  { where = { sectors = { 11 } }, units = { { unit = "jager", count = 3 } } },
  { wave = 5, chance = 0, units = { { unit = "vg" } } },
  { wave = 12, units = { { unit = "luft" } } },
} })
check(#M.list() == 7 and M.list()[1].id == "example_mod#1", "loaded through QM.Data")
spawnMNB2Wave()
check(game() == 3 and tagged("volks") == 1 and tagged("ss") == 0 and #player.deployedVehicles == 1, "wave 1: the game's and the volks")
spawnMNB2Wave()
local ss = {}
for _, d in ipairs(player.deployedTroops) do if d.tag == "ss" then ss[#ss + 1] = d end end
check(#ss == 2 and ss[1].x == 1750 and ss[1].qmWave == "example_mod#1:u1", "wave 2: two SS where the wave comes")
check(game() == 6 and tagged("volks") == 2, "wave 2: the game's too")
spawnMNB2Wave()
check(game() == 6 and tagged("fj") == 1 and tagged("ss") == 4 and tagged("volks") == 3, "wave 3: no soldiers of the game's")
check(#player.deployedVehicles == 3, "wave 3: the game's vehicle still comes")
spawnMNB2Wave()
check(game() == 9 and vcount("tiger") == 2 and vcount("panzer4") == 3, "wave 4: two Tigers and no vehicle of the game's")
spawnMNB2Wave()
check(tagged("vg") == 0 and tagged("jager") == 0, "wave 5: chance 0, and a Campaign entry never comes")
for _ = 6, 11 do spawnMNB2Wave() end
spawnMNB2Wave()
local luft
for _, d in ipairs(player.deployedTroops) do if d.tag == "luft" then luft = d end end
check(luft ~= nil and luft.x == 2501, "wave 12: past wave 11 the game sends them further on: " .. tostring(luft and luft.x))

-- From Lua at a place: the vehicles come there too; with none, where their game spawn puts them.
local _, at = M.spawn({ vehicles = { { tag = "goliath" } } }, 3000, 300)
check(#at == 1 and at[1].x == 2941 and at[1].y == 241, "a vehicle at the place given: " .. tostring(at[1] and at[1].x))
local _, own = M.spawn({ vehicles = { { tag = "goliath" } } })
check(#own == 1 and own[1].x == nil, "a vehicle with no place given comes where the game puts it")
check(player.currentWave == 12, "the game's count goes on")

-- The Campaign: the battle's enemy as it starts, and topped up when it is fought again.
player = { gameState = 0, gameType = 0, gainz = 140, deployedTroops = {}, deployedVehicles = {} }
resetEnemies()
check(game() == 30 and tagged("jager") == 3 and tagged("volks") == 1 and tagged("ss") == 0, "a battle in the Hurtgen Forest: the game's 30, three Jager, a volks")
check(#player.qmWaves == 2, "the entries that came are kept")
player.gainz = 200
player.deployedTroops = {}
resetEnemies()
check(tagged("jager") == 0 and tagged("volks") == 1, "elsewhere, no Jager")
M.add("faction", { { where = { sectors = { ["11"] = true } }, mode = "replace",
  units = { { unit = "base", count = 5 }, { unit = "officer" } }, vehicles = { { tag = "puma", count = 1 } } } }, true)
check(M.list()[1].id == "faction#1", "a faction's entries come first")
player.gainz = 140
player.deployedTroops, player.deployedVehicles = {}, {}
resetEnemies()
check(game() == 0 and tagged("axis") == 5 and tagged("officer") == 1 and tagged("jager") == 3 and vcount("puma") == 1, "replace: only the tables' soldiers")
for _, d in ipairs(player.deployedTroops) do if d.tag == "jager" and d.health > 0 then d.health = 0 break end end
player.deployedVehicles[1].health = 0
replenishEnemies()
check(game() == 0 and tagged("jager") == 4 and count(function(d) return d.tag == "jager" and d.health > 0 end) == 3, "fought again: the Jager topped up")
check(tagged("axis") == 5 and vcount("puma") == 2, "fought again: the rest topped up as needed")
-- Through the game's own start: the vehicles are there once its field is.
player.deployedTroops, player.deployedVehicles, player.ui_mapReset = {}, {}, 1
menu_goButton()
check(tagged("axis") == 5 and tagged("officer") == 1 and tagged("jager") == 3, "a fresh battle: the soldiers, once")
check(vcount("puma") == 1 and vcount("pak38") == 1, "a fresh battle: the entry's vehicle beside the game's: " .. vcount("puma"))
player.ui_mapReset = 0
menu_goButton()
check(vcount("puma") == 1 and tagged("jager") == 3, "fought again: none twice")
player.deployedVehicles[2].health = 0
menu_goButton()
check(vcount("puma") == 2, "fought again: a lost one replaced")
player.gameType = 1
player.deployedTroops = {}
resetEnemies()
check(game() == 30 and tagged("jager") == 0, "outside a Campaign the game's battle is its own")
done()
"#,
    );
}

/// Drones: called in, a drone flies in from its side's edge, circles the spot, then dives on
/// the nearest target (or the spot), or drops its grenades and flies home; the enemy's soldiers
/// in range shoot it down, and a dropper shot down only crashes.
#[test]
fn loiter_ordnance() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
        ],
        r#"
roll = 100
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot)
  p.typez, p.x, p.y, p.rotationz, p.velocity, p.lifeSpan, p.scale, p.expand, p.shrink, p.bounce = typez, x, y, rot, 500, 4, 1, 0, 0, 0
  p.drag, p.spin, p.innerRotation, p.wallImmune = 1, 0, 0, 0
end
frag = { getWidth = function() return 8 end, getHeight = function() return 8 end }
player = { deployedTroops = {}, deployedVehicles = {}, particles = {}, explosions = {} }
--RUNTIMES--
local G = QM.Ordnance
local atan2 = math.atan2 or math.atan
local booms = {}
G.explode = function(g, _, e, x, y, by) booms[#booms + 1] = { id = g.id, x = x, y = y, by = by } end
-- The game's particle update, each frame: the steering hook, the landing (an impact round goes
-- off there), the flight, and the blast once its time is up.
local function frame(dt)
  for i = #player.particles, 1, -1 do
    local p = player.particles[i]
    p.lifeSpan = p.lifeSpan - dt
    if p.qmGuided then G.steer(p, dt) end
    if p.targetx and p.bounce == 0 and distanceCheck(p.x, p.y, p.targetx, p.targety) < 10 then
      p.bounce = 1
      if p.qmImpact then p.velocity, p.lifeSpan = 0, -1 else p.velocity = 0 end
    end
    if p.targetx and p.bounce ~= 1 then
      local rot = atan2(p.y - p.targety, p.x - p.targetx) + math.pi / 2
      p.x = p.x + math.sin(rot + math.pi) * p.velocity * dt
      p.y = p.y - math.cos(rot + math.pi) * p.velocity * dt
    end
    if p.lifeSpan < 0 then
      if p.typez == "fragGrenade" then G.blast(p, p.x, p.y) end
      table.remove(player.particles, i)
    end
  end
end
local function run(seconds, each)
  for f = 1, math.floor(seconds / 0.02) do
    frame(0.02)
    if each and each(f * 0.02) then return f * 0.02 end
  end
end
local function dist(a, x, y) return math.sqrt((a.x - x) ^ 2 + (a.y - y) ^ 2) end

-- What it keeps.
local diver = G.register({ id = "t:diver", kind = "loiter", sprite = "frag", loiter = 5, radius = 100 })
local plain = G.register({ id = "t:plain", kind = "loiter", sprite = "frag" })
local vog = G.register({ id = "t:vog", sprite = "frag", impact = true })
local dropper = G.register({ id = "t:dropper", kind = "loiter", sprite = "frag", radius = 80, drops = { id = "t:vog", count = 3, every = 1 }, guided = true })
check(plain.loiter == 20 and plain.radius == 150 and plain.speed == 150 and plain.health == 1 and plain.shot_chance == 2, "every default")
check(plain.guided and plain.guided.turn_rate == 120 and plain.guided.top_attack, "a diver dives as a guided round, on top")
check(dropper.drops.count == 3 and dropper.drops.every == 1 and dropper.guided == nil, "a dropper drops and never dives")
check(G.register({ id = "t:odd", kind = "loiter", sprite = "frag", radius = 5 }).radius == 150, "a radius out of range: 150")
local c = G.compiledDef({ id = "f:drone", kind = "loiter", sprite = "x.png", loiter = 9, radius = 60, health = 3, shot_chance = 0,
  drops = { id = "f:vog", count = 2, every = 3 } }, "", function() return frag end, nil, "faction")
local cd = G.register(c)
check(cd.radius == 60 and cd.health == 3 and cd.shot_chance == 0 and cd.drops.id == "f:vog", "a compiled entry keeps its drone keys")

-- A diver for the Allies: in from the left, round the spot, then onto the tank.
local tank = { tag = "tiger", x = 640, y = 330, faction = "axis", health = 300, dead = 0 }
player.deployedVehicles = { tank }
local fired = {}
QM.Events.on("ordnance_fired", function(id, _, side) fired[#fired + 1] = id .. ":" .. side end)
check(G.callIn("t:diver", 600, 300, nil, "allied") == true, "a drone is called in")
local d = player.particles[#player.particles]
check(d.x < 0 and d.qmLoiter.state == "in" and d.scale > 1, "it comes from the left, high: " .. d.x)
check(#G.drones() == 1, "one drone in the air")
local circled, lo, hi, turned, lastA = nil, math.huge, 0, 0, nil
run(30, function(t)
  local L = d.qmLoiter
  if L.state == "circle" then
    circled = circled or t
    if t - circled > 1.5 then
      local r = dist(d, 600, 300)
      lo, hi = math.min(lo, r), math.max(hi, r)
      local a = atan2(d.y - 300, d.x - 600)
      if lastA then turned = turned + math.abs((a - lastA + math.pi) % (2 * math.pi) - math.pi) end
      lastA = a
    end
  end
  return #booms > 0
end)
check(circled, "it reached the spot and circled")
check(lo > 70 and hi < 130, "round the spot at its radius: " .. math.floor(lo) .. " to " .. math.floor(hi))
check(turned > math.pi, "it went round: " .. math.floor(math.deg(turned)) .. " degrees")
check(#booms == 1 and booms[1].id == "t:diver" and dist(tank, booms[1].x, booms[1].y) < 15, "it dove onto the Tiger: " .. (booms[1] and math.floor(dist(tank, booms[1].x, booms[1].y)) or "none"))
check(booms[1].by.faction == "allied", "the Allies' explosion")
check(fired[1] == "t:diver:allied", "ordnance_fired")

-- No target near the spot: it dives on the spot.
booms = {}
player.deployedVehicles = {}
G.callIn("t:diver", 600, 300, nil, "allied")
run(40, function() return #booms > 0 end)
check(#booms == 1 and dist({ x = 600, y = 300 }, booms[1].x, booms[1].y) < 15, "with nothing near, on the spot")

-- A dropper for the Axis: from the right, three grenades on the spot, then home, no blast.
booms = {}
G.callIn("t:dropper", 600, 300, nil, "axis")
d = player.particles[#player.particles]
check(d.x > 1200, "the Axis' come from the right")
local gone = run(60, function() return #G.drones() == 0 end)
local vogs = 0
for _, b in ipairs(booms) do
  if b.id == "t:vog" and dist({ x = 600, y = 300 }, b.x, b.y) < 110 then vogs = vogs + 1 end
end
check(gone and vogs == 3 and #booms == 3, "three grenades round the spot, and home: " .. vogs .. " of " .. #booms)
check(d.qmLoiter.state == "gone" and dist(d, 600, 300) > 1200, "flown off")

-- Shot down: an enemy in range hits it every second (roll 1 of 100); health 2.
booms = {}
roll = 1
local downs = {}
QM.Events.on("ordnance_downed", function(id, x, y, side) downs[#downs + 1] = id .. ":" .. side end)
local foe = { x = 300, y = 300, faction = "axis", health = 100, dead = 0, weapon = { range = 400 } }
local friend = { x = 300, y = 320, faction = "allied", health = 100, dead = 0, weapon = { range = 400 } }
player.deployedTroops = { foe, friend }
local tough = G.register({ id = "t:tough", kind = "loiter", sprite = "frag", health = 2, shot_chance = 100 })
G.callIn("t:tough", 600, 300, nil, "allied")
d = player.particles[#player.particles]
local downAt = run(30, function() return d.qmLoiter.state == "down" end)
check(downAt and d.qmLoiter.hits == 2, "two hits bring it down")
check(dist(d, 300, 300) < 420, "within the soldier's range: " .. math.floor(dist(d, 300, 300)))
local fx, fy = d.x, d.y
run(3, function() return #booms > 0 end)
check(#booms == 1 and booms[1].id == "t:tough" and dist({ x = fx, y = fy }, booms[1].x, booms[1].y) < 40, "a diver shot down goes off where it falls")
check(downs[1] == "t:tough:allied", "ordnance_downed")
-- Its own side never shoots at it; a dropper shot down only crashes.
player.deployedTroops = { friend }
G.callIn("t:tough", 600, 300, nil, "allied")
d = player.particles[#player.particles]
run(8)
check(d.qmLoiter.hits == 0, "its own side holds fire")
player.particles = {}
booms = {}
player.deployedTroops = { foe }
local weak = G.register({ id = "t:weak", kind = "loiter", sprite = "frag", shot_chance = 100, drops = { id = "t:vog", count = 9, every = 5 } })
G.callIn("t:weak", 600, 300, nil, "allied")
d = player.particles[#player.particles]
run(20, function() return d.qmLoiter.state == "down" end)
local dropsBefore = #booms
run(3)
local still = false
for _, p in ipairs(player.particles) do if p == d then still = true end end
check(d.qmLoiter.state == "down" and #booms == dropsBefore and not still, "a dropper shot down only crashes")
check(G.down(d) == false, "down only once")
done()
"#,
    );
}

/// Guided ordnance: a guided round locks on the nearest enemy near its mark and meets a moving
/// target, turns no faster than its turn rate, looks again when its target dies, goes for
/// what a launcher fired at, and a top-attack round climbs, dives and skips glancing blows.
#[test]
fn guided_ordnance() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "vehicles_runtime.lua",
        ],
        r#"
roll = 1
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot)
  p.typez, p.x, p.y, p.rotationz, p.velocity, p.lifeSpan, p.scale, p.expand, p.shrink, p.bounce = typez, x, y, rot, 500, 4, 1, 0, 0, 0
end
frag = { getWidth = function() return 8 end, getHeight = function() return 8 end }
player = { deployedTroops = {}, deployedVehicles = {}, particles = {}, explosions = {} }
--RUNTIMES--
local G = QM.Ordnance
-- The game's flight, each frame: the steering hook, then straight at the target point; true
-- once within 10 of it (where the game sets off a rifle grenade or an impact one).
local function fly(part, frames, each)
  for f = 1, frames do
    if part.qmGuided then G.steer(part, 0.02) end
    local rot = (math.atan2 or math.atan)(part.y - part.targety, part.x - part.targetx) + 1.57079632679
    part.rotationz = rot
    part.x = part.x + math.sin(rot + math.pi) * part.velocity * 0.02
    part.y = part.y - math.cos(rot + math.pi) * part.velocity * 0.02
    if each then each(f) end
    if math.sqrt((part.x - part.targetx) ^ 2 + (part.y - part.targety) ^ 2) < 10 then return f end
  end
end
local function dist(a, b) return math.sqrt((a.x - b.x) ^ 2 + (a.y - b.y) ^ 2) end

local shooter = { x = 0, y = 0, rotation = 0, faction = "allied", xp = 0, health = 100, dead = 0 }
local friend = { x = 600, y = 0, faction = "allied", health = 100, dead = 0 }
local foe = { x = 650, y = 40, faction = "axis", health = 100, dead = 0 }
local tank = { tag = "tiger", x = 600, y = 200, faction = "axis", health = 300, dead = 0 }
player.deployedTroops = { shooter, friend, foe }
player.deployedVehicles = { tank }

-- What it keeps.
local plain = G.register({ id = "t:plain", sprite = "frag" })
local atgm = G.register({ id = "t:atgm", sprite = "frag", kind = "rifle", guided = { turn_rate = 180, seek = 300, top_attack = true } })
local seeker = G.register({ id = "t:seeker", sprite = "frag", guided = true })
local slow = G.register({ id = "t:slow", sprite = "frag", kind = "rifle", guided = { turn_rate = 30, seek = 2000, targets = "both" } })
local men = G.register({ id = "t:men", sprite = "frag", guided = { targets = "soldiers", seek = 200 } })
check(plain.guided == nil, "a plain grenade is not guided")
check(atgm.guided.turn_rate == 180 and atgm.guided.seek == 300 and atgm.guided.targets == "vehicles" and atgm.guided.top_attack, "the keys as set")
check(seeker.guided.turn_rate == 120 and seeker.guided.seek == 250 and seeker.guided.targets == "vehicles" and not seeker.guided.top_attack, "true: every default")
local mortar = G.register({ id = "t:mortar", kind = "mortar", guided = true })
check(mortar.guided == nil, "a mortar is never guided")
check(G.register({ id = "t:odd", sprite = "frag", guided = { targets = "planes" } }).guided.targets == "vehicles", "an unknown targets: vehicles")
-- A faction's or qm.toml's entry, as the loader compiles it, keeps its guided.
local c = G.compiledDef({ id = "f:atgm", kind = "rifle", sprite = "x.png", guided = { turn_rate = 60, seek = 250, targets = "both", top_attack = true } },
  "", function() return frag end, nil, "faction")
local cg = G.register(c).guided
check(cg and cg.turn_rate == 60 and cg.targets == "both" and cg.top_attack, "a compiled entry keeps guided")

-- The nearest enemy near the mark, never its own side.
check(G.seek(600, 0, 300, "vehicles", "allied") == tank, "vehicles: the Tiger")
check(G.seek(600, 0, 300, "soldiers", "allied") == foe, "soldiers: the enemy, not the friend nearer the mark")
check(G.seek(600, 0, 100, "vehicles", "allied") == nil, "none within seek")
check(G.seek(600, 160, 300, "both", "allied") == tank, "both: the nearest of either")

-- A moving tank is met; a plain grenade lands on the mark.
local p = G.launch(shooter, plain, 600, 0)
check(fly(p, 400) and dist(p, tank) > 150, "a plain grenade lands where it was thrown")
p = G.launch(shooter, seeker, 600, 0)
check(p.qmGuided and p.qmImpact and p.qmMarkX == 600, "a thrown guided round goes off where it meets its target")
check(p.lifeSpan > 4 - 0.001, "a fuse long enough to turn: " .. p.lifeSpan)
local f = fly(p, 400, function() tank.y = tank.y + 100 * 0.02 end)
check(f and p.qmLock == tank and dist(p, tank) < 12, "the moving Tiger is met: " .. tostring(f) .. ", " .. math.floor(dist(p, tank)))

-- Turn rate: never more than 30 degrees a second.
tank.x, tank.y = 0, 800
p = G.launchFlat(shooter, slow, 600, 0)
p.qmLock = tank
local most, last = 0, p.qmHeading
fly(p, 50, function()
  local d = math.abs((p.qmHeading - last + math.pi) % (2 * math.pi) - math.pi)
  if d > most then most = d end
  last = p.qmHeading
end)
check(most <= math.rad(30) * 0.02 + 1e-9 and most > 0, "it turns at most its rate: " .. math.deg(most) / 0.02)

-- Its target dies: it looks again from there.
tank.x, tank.y = 600, 200
local other = { tag = "panzer4", x = 640, y = 260, faction = "axis", health = 100, dead = 0 }
player.deployedVehicles[2] = other
p = G.launch(shooter, seeker, 600, 0)
G.steer(p, 0.02)
check(p.qmLock == tank, "locked on the Tiger")
tank.health = 0
G.steer(p, 0.02)
check(p.qmLock == other, "the Tiger burns: the Panzer next to it")
tank.health = 300
player.deployedVehicles[2] = nil

-- A launcher's shot goes for what it fired at; soldiers only skips the tank.
p = G.launch(shooter, men, 650, 40, foe)
check(p.qmLock == foe, "a launcher's target")
p = G.launch(shooter, seeker, 650, 40, foe)
check(p.qmLock == nil, "a round for vehicles never takes a soldier as its target")
p = G.launch(shooter, men, 600, 200, tank)
G.steer(p, 0.02)
check(p.qmLock == foe, "soldiers only: the soldier near the tank")

-- Top attack: up while far off, down on the last stretch, and through the Tiger's armour.
p = G.launchFlat(shooter, atgm, 600, 200)
G.steer(p, 0.02)
check(p.lob == 0 and p.expand > 0, "it climbs")
p.scale = 2
p.x, p.y = 500, 200
G.steer(p, 0.02)
check(p.expand == 0 and p.shrink > 0, "it dives")
roll = 1
check(__qm_veh_struck(tank, shooter) == false, "a Tiger turns an ordinary hit aside (roll 1)")
G.now = { g = atgm, at = 1 }
check(__qm_veh_struck(tank, shooter) == true, "a top-attack round's explosion goes in")
G.now = { g = plain, at = 1 }
check(__qm_veh_struck(tank, shooter) == false, "a plain one's does not")
G.now = nil

-- Called in (an ability or a battle condition): fired from the side's own edge, at the spot.
player.particles = {}
local fired = {}
QM.Events.on("ordnance_fired", function(id, dude, side) fired[#fired + 1] = id .. ":" .. side end)
check(G.callIn("t:atgm", 600, 200, nil, "allied") == true, "a guided round can be called in")
local inP = player.particles[#player.particles]
check(inP and inP.qmGuided and inP.typez == "rifleGrenade", "a guided rifle round in the air")
check(inP.x < 600 and inP.y < 200, "allied: from the left, above: " .. inP.x .. ", " .. inP.y)
check(inP.qmBy.faction == "allied" and inP.qmBy.qmFiredIn, "fired for the allies, by no soldier")
f = fly(inP, 400)
check(f and dist(inP, tank) < 12, "it meets the Tiger")
check(G.callIn("t:seeker", 600, 200, nil, "axis") == true, "a thrown one too")
inP = player.particles[#player.particles]
check(inP.typez == "fragGrenade" and inP.x > 600, "axis: from the right: " .. inP.x)
check(G.callIn("t:plain", 600, 200) == false, "an unguided grenade is not called in")
local before = #player.particles
G.fireIn(G.register({ id = "t:pair", sprite = "frag", kind = "rifle", guided = true, shots = 2 }), 600, 200, "allied")
check(#player.particles == before + 2, "shots: two rounds")

-- Through the game's own rifle grenade (a class skill, a side's stand-in): guided too.
local function game_rifling(d, x, y)
  local part = {}
  addParticle(part, "rifleGrenade", d.x, d.y, 0)
  table.insert(player.particles, part)
  part.targetx, part.targety, part.lob = x + 30, y + 30, 600
end
player.particles = {}
G.fireWith(game_rifling, atgm, shooter, 600, 200)
p = player.particles[1]
check(p.qmGuided and p.qmMarkX == 600 and p.qmBy == shooter, "a rifle round on a skill is guided")
f = fly(p, 400)
check(f and p.qmLock == tank and dist(p, tank) < 12, "and meets the Tiger")
player.particles = {}
G.fireWith(game_rifling, G.register({ id = "t:dumb", sprite = "frag", kind = "rifle" }), shooter, 600, 200)
check(not player.particles[1].qmGuided and player.particles[1].qmBy == nil, "one that is not, as before")

-- The end of its fuse: a flat round goes off, once.
local ended = {}
G.explode = function(g, _, e, x, y, by) ended[#ended + 1] = { g.id, x, by } end
p = G.launchFlat(shooter, slow, 600, 0)
p.x, p.lifeSpan = 300, -0.01
G.steer(p, 0.02)
check(#ended == 1 and ended[1][1] == "t:slow" and ended[1][2] == 300 and ended[1][3] == shooter, "it goes off where it is")
check(p.targetx == nil and p.typez ~= "rifleGrenade", "and the game only takes it away")
p = G.launch(shooter, seeker, 600, 0)
p.lifeSpan = -0.01
G.steer(p, 0.02)
check(#ended == 1 and p.typez == "fragGrenade", "a thrown one goes off as the game's")
check(fired[1] == "t:atgm:allied" and fired[2] == "t:seeker:axis" and #fired == 2, "ordnance_fired for each")
done()
"#,
    );
}

/// Vehicle overlays: where each is drawn as it follows the body or the turret, spin, when it
/// shows (moving, stopped, firing by gun), the target it turns to (the gun's, the machine
/// gun's, the nearest enemy in range) at its turn rate and back, the most specific layer's
/// list, [] taking them away, a variant's own, a qm.toml file, and the vehicle_fired event.
#[test]
fn vehicle_overlays() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "vehicles_runtime.lua",
            "ai_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
local now = 0
local drawn = {}
local function image(name, w, h) return { name = name, getWidth = function() return w end, getHeight = function() return h end } end
love = { timer = { getTime = function() return now end },
  graphics = { draw = function(img, x, y, a, sx, sy, ox, oy)
    drawn[#drawn + 1] = { name = img.name, x = x, y = y, a = a, sx = sx, sy = sy, ox = ox, oy = oy }
  end } }
hatch, gun, flash, dust, rotor = image("hatch", 20, 20), image("gun", 22, 40), image("flash", 16, 20), image("dust", 90, 40), image("rotor", 100, 100)
player = { deployedVehicles = {}, deployedTroops = {} }
function standarize() end
--RUNTIMES--
local V = QM.Vehicles
local function near(a, b) return math.abs(a - b) < 1e-6 end
local function frame(veh)
  drawn = {}
  __qm_veh_parts(veh, "above_body")
  __qm_veh_parts(veh, "above_turret")
  __qm_veh_parts_top()
  local by = {}
  for _, d in ipairs(drawn) do by[d.name] = d end
  return by
end
local tank = { tag = "sherman", faction = "allied", x = 100, y = 200, rotation = 0, turret = 1,
  turretCurrentAngle = math.pi / 2, secondTurret = 0, coaxCurrentAmmo = 50, flagged = 0 }
player.deployedVehicles[1] = tank

V.set("sherman", { overlays = {
  { image = "hatch", follows = "turret", offset = { 10, 0 }, layer = "above_turret" },
  { image = "gun", follows = "target", offset = { 0, -40 }, pivot = { 0, -8 }, range = 300, turn_rate = 90 },
  { image = "flash", when = "firing", gun = "coax" },
  { image = "dust", when = "moving", size = { 45, 20 }, layer = "top" },
  { image = "rotor", spin = 90, when = "stopped" },
  { image = "nothing" },
  { image = "hatch", follows = "sideways" },
} })
check(#V.get("sherman").overlays == 6, "an overlay without an image is left out, an unknown follows falls back")

-- Body and turret: the offset turns with what it follows.
local d = frame(tank)
check(d.hatch and near(d.hatch.x, 100) and near(d.hatch.y, 210) and near(d.hatch.a, math.pi / 2), "the turret's hatch, turned with it")
check(d.gun and near(d.gun.x, 100) and near(d.gun.y, 160) and near(d.gun.a, 0) and near(d.gun.oy, 20 - 8), "the gun on the body, its pivot, at the front with no enemy")
check(d.rotor and not d.dust and not d.flash, "stopped: the rotor, no dust, no flash")
check(drawn[#drawn].name == "hatch" or drawn[#drawn].name == "rotor", "the layers in order")

local function advance(veh, secs)
  local last
  for _ = 1, math.floor(secs / 0.05 + 0.5) do
    now = now + 0.05
    last = frame(veh)
  end
  return last
end

-- Spin and moving.
now = 0.1
tank.y = 205
d = frame(tank)
check(d.dust and near(d.dust.sx, 0.5) and near(d.dust.sy, 0.5) and not d.rotor, "moving: dust at its size, no rotor")
now = 0.2
d = frame(tank)
check(d.dust, "still moving a moment after")
d = advance(tank, 1)
check(d.rotor and not d.dust and near(math.deg(d.rotor.a), 90 * 1.2), "stopped again, spun 90 degrees a second: " .. tostring(d.rotor and math.deg(d.rotor.a)))

-- Firing: the coax's shots show the flash for its time; the main gun's do not.
tank.coaxCurrentAmmo = 49
d = frame(tank)
check(d.flash, "a coax shot")
d = advance(tank, 0.2)
check(not d.flash, "gone after 0.15 s")
__qm_veh_fired(tank, nil, 25)
d = frame(tank)
check(not d.flash, "a main-gun shot is not the coax's")

-- The target: the nearest enemy in range, turned to at 90 degrees a second; the gun's own
-- target over it; back to the front with none; the machine gun's.
tank.y = 200
local ally = { x = 100, y = 100, faction = "allied", health = 100, dead = 0 }
local far = { x = 1000, y = 160, faction = "axis", health = 100, dead = 0 }
local foe = { x = 0, y = 160, faction = "axis", health = 100, dead = 0 }
player.deployedTroops = { ally, far, foe }
d = advance(tank, 0.5)
check(near(math.deg(d.gun.a), 45), "turning to the foe on its left, 90 degrees a second: " .. math.deg(d.gun.a))
d = advance(tank, 1)
check(near(d.gun.a, math.pi / 2), "on it")
local other = { x = 100, y = -40, faction = "axis", health = 100, dead = 0 }
player.deployedTroops[4] = other
local seen = {}
QM.Events.on("vehicle_fired", function(v, t) seen[#seen + 1] = t end)
__qm_veh_fired(tank, other, 25)
check(seen[1] == other, "vehicle_fired with its target")
d = advance(tank, 1.5)
check(near(math.abs(d.gun.a), math.pi), "the gun's target, behind it, over the nearer foe: " .. math.deg(d.gun.a))
foe.dead, other.dead = 1, 1
d = advance(tank, 2.5)
check(near(d.gun.a, 0), "none alive in range: back to the front: " .. math.deg(d.gun.a))
foe.dead = 0
player.deployedTroops = { ally, far, other, foe }
tank.coaxTgt, tank.vehicleTarget = 4, 0
d = advance(tank, 1.5)
check(near(d.gun.a, math.pi / 2), "the machine gun's target")
other.dead = 0
check(QM.AI.target(tank, other), "QM.AI.target")
d = advance(tank, 1.5)
check(near(math.abs(d.gun.a), math.pi), "the target QM.AI ordered, over the machine gun's: " .. math.deg(d.gun.a))
QM.AI.target(tank, nil)
d = advance(tank, 1.5)
check(near(d.gun.a, math.pi / 2), "cleared: the machine gun's again")
other.dead = 1

-- The most specific layer gives the list; [] takes them away; a variant's own.
V.set("allied", { overlays = { { image = "dust" } } })
local jeep = { tag = "jeep", faction = "allied", x = 0, y = 0, rotation = 0 }
d = frame(jeep)
check(d.dust and not d.hatch, "the side's")
V.set("jeep", { overlays = {} })
d = frame(jeep)
check(next(d) == nil, "[] takes them away")
V.variant("sherman", "easy8", { overlays = { { image = "rotor" } } })
local easy = { tag = "sherman", faction = "allied", x = 0, y = 0, rotation = 0, qmVariant = "easy8" }
d = frame(easy)
check(d.rotor and not d.hatch, "a variant's own")

-- The top layer only for vehicles the player can see.
local hidden = { tag = "kubel", faction = "axis", x = 0, y = 0, rotation = 0, flagged = 0 }
V.set("axis", { overlays = { { image = "dust", layer = "top" } } })
player.deployedVehicles = { hidden }
drawn = {}
__qm_veh_parts_top()
check(#drawn == 0, "an unseen enemy's top overlays are not drawn")
hidden.flagged = 10
__qm_veh_parts_top()
check(#drawn == 1, "a seen one's are")

-- qm.toml: a file through QM.Data.
QM.Data.image = function(path) if path == "C:/m/hatch.png" then return hatch end end
V.load("example_mod", { m20 = { overlays = { { image_file = "C:/m/hatch.png", offset = { 0, 5 } }, { image_file = "C:/m/gone.png" } } } })
check(#V.get("m20").overlays == 1, "a qm.toml file, one missing left out")
local m20 = { tag = "m20", faction = "allied", x = 0, y = 0, rotation = math.pi }
d = frame(m20)
check(d.hatch and near(d.hatch.y, -5), "drawn turned with the body")
-- Manned and unmanned: while the vehicle's gunner is in, or out.
local crewed = { tag = "deuce", faction = "allied", x = 0, y = 0, rotation = 0, gunner = 1 }
crewman, lid = image("crewman", 10, 10), image("lid", 10, 10)
V.set("deuce", { overlays = { { image = "crewman", when = "manned" }, { image = "lid", when = "unmanned" } } })
d = frame(crewed)
check(d.crewman and not d.lid, "manned: shown while the gunner is in")
crewed.gunner = 0
d = frame(crewed)
check(d.lid and not d.crewman, "unmanned: while he is out")
done()
"#,
    );
}

/// Vehicle guns that fire ordnance: a placed gun's shot leaves as the round from its muzzle
/// and the guided one finds its target; the game's shot is skipped, a queued one (a direct
/// hit, the far explosion after a near miss) turned into the game's empty crediting; the most
/// specific layer's fires, "" the game's gun again; a qm.toml id through its mod; an unknown
/// id leaves the shot to the game.
#[test]
fn vehicle_fires() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "vehicles_runtime.lua",
        ],
        r#"
roll = 1
function randNbr(n) return math.min(roll, n) end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function addParticle(p, typez, x, y, rot)
  p.typez, p.x, p.y, p.rotationz, p.velocity, p.lifeSpan, p.scale, p.expand, p.shrink, p.bounce = typez, x, y, rot, 500, 4, 1, 0, 0, 0
end
function standarize() end
function crediting() end
frag = { getWidth = function() return 8 end, getHeight = function() return 8 end }
player = { deployedTroops = {}, deployedVehicles = {}, particles = {}, explosions = {}, delayedAction = {} }
--RUNTIMES--
local G, V = QM.Ordnance, QM.Vehicles
local function fly(part, frames, each)
  for f = 1, frames do
    if part.qmGuided then G.steer(part, 0.02) end
    local rot = (math.atan2 or math.atan)(part.y - part.targety, part.x - part.targetx) + 1.57079632679
    part.rotationz = rot
    part.x = part.x + math.sin(rot + math.pi) * part.velocity * 0.02
    part.y = part.y - math.cos(rot + math.pi) * part.velocity * 0.02
    if each then each(f) end
    if math.sqrt((part.x - part.targetx) ^ 2 + (part.y - part.targety) ^ 2) < 10 then return f end
  end
end
local function dist(a, b) return math.sqrt((a.x - b.x) ^ 2 + (a.y - b.y) ^ 2) end
local function near(a, b) return math.abs(a - b) < 1e-6 end

G.register({ id = "ir:javelin", sprite = "frag", guided = { turn_rate = 180, seek = 300, top_attack = true } })
G.register({ id = "ir:rocket", sprite = "frag", kind = "rifle" })
local gun = { tag = "m5", faction = "allied", x = 0, y = 0, rotation = math.pi / 2, turret = 0, skill = 60, health = 100 }
local tank = { tag = "tiger", faction = "axis", x = -600, y = 0, health = 300, dead = 0 }
player.deployedVehicles = { gun, tank }

-- Not set: the game's shot.
check(__qm_veh_fired(gun, tank, 75) == false and #player.particles == 0, "no fires: the game's shot")

-- The shot leaves from the muzzle (40 in front of the gun, which faces left) as the round.
V.set("m5", { fires = "ir:javelin", muzzle = { 0, 40 } })
local seen = {}
QM.Events.on("vehicle_fired", function(v, t) seen[#seen + 1] = t end)
check(__qm_veh_fired(gun, tank, 75) == true, "the game's shot is skipped")
check(seen[1] == tank, "vehicle_fired still sent")
local p = player.particles[1]
check(p and p.qmOrdnance == "ir:javelin" and near(p.x, -40) and near(p.y, 0), "the round, from the muzzle: " .. tostring(p and p.x) .. ", " .. tostring(p and p.y))
check(p.qmBy.faction == "allied" and p.qmBy.qmVehicle == gun and p.qmLock == tank, "the gun's side, locked on its target")
check(#player.delayedAction == 1 and player.delayedAction[1].action == "crediting", "a stand-in for the action the game's caller writes to")
local f = fly(p, 400, function() tank.y = tank.y + 80 * 0.02 end)
check(f and dist(p, tank) < 12, "the guided round meets the moving tank: " .. math.floor(dist(p, tank)))

-- A queued direct hit becomes crediting; a near miss's tracer and its far explosion too.
player.particles, player.delayedAction = {}, {}
local a = { action = "ATdirectHit", timer = 1, arg1 = gun, arg2 = tank }
__qm_veh_queued(gun, a)
check(a.action == "crediting" and #player.particles == 1, "a direct hit: the round instead")
check(__qm_veh_fired(gun, tank) == true and #player.delayedAction == 0, "a near miss: the round, no stand-in")
local far = { action = "distantHitEffects", timer = 2 }
__qm_veh_queued(gun, far)
check(far.action == "crediting", "its far explosion is not heard")
far = { action = "distantHitEffects", timer = 2 }
__qm_veh_queued(gun, far)
check(far.action == "distantHitEffects", "only once")

-- A rifle kind flies flat; the turret's facing places the muzzle.
V.set("sherman", { fires = "ir:rocket", muzzle = { 0, 50 } })
local sherman = { tag = "sherman", faction = "allied", x = 100, y = 100, rotation = 0, turret = 1, turretCurrentAngle = math.pi, skill = 50 }
player.particles = {}
__qm_veh_fired(sherman, tank, 25)
p = player.particles[1]
check(p and p.typez == "rifleGrenade" and near(p.x, 100) and near(p.y, 50), "flat, from the turret's muzzle")

-- The most specific layer; "" the game's gun again; a queued shot left alone.
V.set("allied", { fires = "ir:rocket" })
V.set("sherman", { fires = "" })
player.particles = {}
check(__qm_veh_fired(sherman, tank, 25) == false and #player.particles == 0, "\"\": the game's gun")
a = { action = "ATdirectHit", timer = 1, arg1 = sherman, arg2 = tank }
__qm_veh_queued(sherman, a)
check(a.action == "ATdirectHit", "its queued hit stays")
local jeep = { tag = "jeep", faction = "allied", x = 0, y = 0, rotation = 0, skill = 50 }
check(__qm_veh_fired(jeep, tank, 25) == true, "the side's")

-- qm.toml: a bare id is the mod's; an unknown one leaves the shot to the game.
G.register({ id = "example_mod:tow", sprite = "frag", kind = "rifle" })
V.load("example_mod", { halfTrack = { fires = "tow" }, kubel = { fires = "nothing" } })
player.particles = {}
check(__qm_veh_fired({ tag = "halfTrack", faction = "allied", x = 0, y = 0, rotation = 0 }, tank, 25) == true
  and player.particles[1].qmOrdnance == "example_mod:tow", "a qm.toml id through its mod")
check(__qm_veh_fired({ tag = "kubel", faction = "axis", x = 0, y = 0, rotation = 0 }, gun, 25) == false, "an unknown id: the game's shot")
check(__qm_veh_fired(gun, nil, 25) == false, "no target: the game's")
done()
"#,
    );
}

/// Aircraft that land: called in, one flies in from its side's edge, comes down over the spot,
/// delivers its soldiers, crates and healing once, hovers (or stands, land = true) for its time
/// and flies back out; the enemy's soldiers and anti-aircraft guns shoot it down, and then it
/// crashes, goes off and leaves its wreck, its load lost; drawn with its spinning overlay.
#[test]
fn aircraft_lands() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "air_runtime.lua",
        ],
        r#"
roll = 100
function randNbr(n) return math.min(roll, n) end
function addParticle(p, typez, x, y, rot) p.typez, p.x, p.y = typez, x, y end
function delayUpdate(dt) end
function mapReset() end
local function image(name, w, h) return { name = name, getWidth = function() return w end, getHeight = function() return h end } end
heli, rotor, wreckImg = image("heli", 60, 80), image("rotor", 100, 100), image("wreck", 60, 80)
local drawn = {}
love = { graphics = { setColor = function() end, draw = function(img, x, y, a, sx, sy, ox, oy)
  drawn[#drawn + 1] = { name = img.name, x = x, y = y, a = a, sx = sx, sy = sy, ox = ox, oy = oy }
end } }
player = { deployedTroops = {}, deployedVehicles = {}, particles = {}, explosions = {}, lootables = {} }
--RUNTIMES--
local G, A = QM.Ordnance, QM.Air
local function near(a, b, e) return math.abs(a - b) < (e or 1e-6) end
local made, healed, booms, placed = {}, {}, {}, {}
QM.Abilities = { make_soldier = function(unit, class, x, y) made[#made + 1] = { side = "allied", unit = unit, class = class, x = x, y = y } return {} end,
  heal = function(h, x, y, amount) healed[#healed + 1] = { radius = h.radius, x = x, y = y, amount = amount } return 1 end }
QM.Waves = { soldier = function(unit, x, y, class) made[#made + 1] = { side = "axis", unit = unit, class = class, x = x, y = y } return {} end }
QM.Map = { place = function(object, x, y, o) placed[#placed + 1] = { object = object, x = x, y = y, image = o.image } return {} end }
G.explode = function(g, _, e, x, y) booms[#booms + 1] = { id = g.id, e = e, x = x, y = y } return {} end
local events = {}
for _, name in ipairs({ "ordnance_delivered", "ordnance_downed" }) do
  QM.Events.on(name, function(id, x, y, side) events[#events + 1] = name .. ":" .. tostring(id) .. ":" .. tostring(side) end)
end
QM.Events.on("ordnance_fired", function(id, dude, side) events[#events + 1] = "ordnance_fired:" .. tostring(id) .. ":" .. tostring(side) end)
local function run(secs) for _ = 1, math.floor(secs / 0.05 + 0.5) do delayUpdate(0.05) end end

local g = G.register({ id = "ir:blackhawk", kind = "lands", sprite = "heli", speed = 200, hover = 5,
  soldiers = { { unit = "para", class = "medic", count = 2 }, { count = 1 } },
  contents = { "loot_medPack" }, shots = 4, heal = { amount = 50, radius = 200 }, wreck = "wreckImg",
  overlays = { { image = "rotor", size = { 50, 50 }, offset = { 0, -10 }, spin = 720 }, { image = "missing" } } })
check(g and g.kind == "lands" and g.hover == 5 and g.health == 6 and g.cargo == 1 and #g.overlays == 1, "its keys, a missing overlay left out")
check(g.explosion == "bombExplosion", "it goes off as a bomb unless set")
check(G.callIn(g, 500, 400) == true and events[1] == "ordnance_fired:ir:blackhawk:allied", "called in")
local c = A.list()[1]
check(c and near(c.x, 500 - A.REACH) and near(c.scale, A.CRUISE), "the Allies' comes in from the left, up high")

-- In at its speed (about 1110 away at 200), down over the spot.
run(5)
check(c.state == "in" and #made == 0, "on its way, nothing yet")
run(1)
check(c.state == "descend" and near(c.x, 500) and near(c.y, 400), "over the spot: " .. c.state)
check(#made == 0, "nothing yet")
run(1.2)
check(c.state == "hover" and near(c.scale, A.HOVER), "hovering: " .. c.state)
check(#made == 3 and made[1].unit == "para" and made[1].class == "medic" and made[3].unit == nil and made[1].side == "allied", "its soldiers")
check(#player.lootables == 1 and player.lootables[1].name == "cargoCrate" and player.lootables[1].argument == 4
  and player.lootables[1].qmDrop == "ir:blackhawk", "a crate of four of its contents")
check(#healed == 1 and healed[1].amount == 50 and healed[1].radius == 200 and near(healed[1].x, 500), "the soldiers near the spot healed")
check(events[2] == "ordnance_delivered:ir:blackhawk:allied", "ordnance_delivered")

-- Drawn: the shadow, the body, the rotor turning.
drawn = {}
__qm_air_draw()
check(#drawn == 3 and drawn[2].name == "heli" and near(drawn[2].sx, A.HOVER) and drawn[3].name == "rotor", "shadow, body, rotor")
check(near(drawn[3].sx, 0.5 * A.HOVER) and near(math.sqrt((drawn[3].x - 500) ^ 2 + (drawn[3].y - 400) ^ 2), 10 * A.HOVER, 1e-3), "the rotor at its size and offset")
check(-math.sin(drawn[2].a) > 0.9, "the nose, at the bottom of the image as a vehicle's, points the way it came in: right")
local turned = drawn[3].a
run(0.1)
drawn = {}
__qm_air_draw()
check(near(drawn[3].a - turned, math.rad(72), 1e-3), "spinning 720 degrees a second")

-- Its time over the spot, then up and away, delivering once.
run(5)
check(c.state == "climb" or c.state == "out", "climbing away: " .. c.state)
run(10)
check(#A.list() == 0 and #made == 3 and #player.lootables == 1, "gone, delivered once")

-- land = true: it sets down; the Axis's comes from the right with its own soldiers; no heal.
local h = G.register({ id = "ir:hip", kind = "lands", sprite = "heli", land = true, hover = 2, speed = 400,
  soldiers = { { unit = "grenadier", count = 2 } }, heal = { amount = "full" }, shot_chance = 0 })
check(h.cargo == 0 and h.heal.amount == "full", "no crates without contents")
G.callIn(h, 1000, 300, nil, "axis")
c = A.list()[1]
check(near(c.x, 1000 + A.REACH), "the Axis's from the right")
run(4.5)
check(c.state == "landed" and near(c.scale, 1), "set down: " .. c.state)
check(#made == 5 and made[4].side == "axis" and made[4].unit == "grenadier", "the Axis's soldiers")
check(#healed == 1, "an Axis aircraft heals no one")
run(1)
check(c.state == "landed", "still there")
run(2)
check(c.state == "climb", "off again")
A.reset()

-- Shot down: the enemy's soldiers in range, once a second; an AA gun five times as often.
local foe = { faction = "axis", x = 500, y = 500, health = 100, dead = 0, weapon = { range = 600 } }
player.deployedTroops = { foe }
local tough = G.register({ id = "ir:little", kind = "lands", sprite = "heli", health = 2, shot_chance = 10,
  soldiers = { { count = 4 } }, explosion = "frag", wreck = "wreckImg" })
roll = 10
made, booms, placed, events = {}, {}, {}, {}
G.callIn(tough, 500, 400)
c = A.list()[1]
run(3)
check(c.state == "in" and c.hits == 0, "out of his range")
run(3)
check(c.hits >= 1, "hit once in range: " .. c.hits)
run(2)
check(c.state == "down" or c.state == "gone", "two hits: down")
run(1.2)
check(#A.list() == 0 and #booms == 1 and booms[1].e == "frag", "it goes off as its explosion: " .. tostring(booms[1] and booms[1].e))
check(#placed == 1 and placed[1].object == "decal" and placed[1].image == "wreckImg", "its wreck")
check(#made == 0, "its soldiers lost")
local downed = false
for _, e in ipairs(events) do if e == "ordnance_downed:ir:little:allied" then downed = true end end
check(downed, "ordnance_downed")

player.deployedTroops = {}
roll = 50
local flak = { tag = "flak38", faction = "axis", x = 500, y = 900, health = 100, dead = 0 }
player.deployedVehicles = { flak }
G.callIn(tough, 500, 400)
c = A.list()[1]
run(9)
check(c.state == "down" or c.state == "gone", "an AA gun: 10 x 5 in 100")
A.reset()
roll = 100
player.deployedVehicles = {}

-- A down one with nothing left to lose, and A.down by hand; mapReset clears the sky.
G.callIn(tough, 500, 400)
c = A.list()[1]
check(A.down(c) == true and A.down(c) == false, "down once")
G.callIn(tough, 500, 400)
mapReset()
check(#A.list() == 0, "a new map: none")

-- Carrying nothing: a warning, still flies.
check(G.register({ id = "ir:empty", kind = "lands", sprite = "heli" }).cargo == 0, "empty")
done()
"#,
    );
}

#[test]
fn civilians() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "civilians_runtime.lua",
        ],
        r#"
roll = 50
function randNbr(n) return math.min(roll, n) end
function neutralsUpdate(dt) end
function mapReset() end
local calls = {}
function soldierMissed(a1, a2) calls[#calls + 1] = "missed" end
function soldierHit(a1, a2) calls[#calls + 1] = "hit" end
function soldierMissed2(a1, a2) calls[#calls + 1] = "missed2" end
function soldierHit2(a1, a2) calls[#calls + 1] = "hit2" end
function createExplosion(tag, x, y, dad)
  player.explosions[#player.explosions + 1] = { x = x, y = y, blastRadius = 200, fragRadius = 150, fragDamage = 30, dad = dad }
end
function airBurst(x, y) end
function convertedId(id) return id end
function alliedFrontLine() return 0 end
local texts, bloods = {}, 0
function floatyText(d, t) texts[#texts + 1] = t end
function spawnBlood(c) bloods = bloods + 1 end
function los() return true end
local function image(name) return { name = name, getWidth = function() return 20 end, getHeight = function() return 30 end } end
civIdle, civScared, civPinned, civDead = image("idle"), image("scared"), image("pinned"), image("dead")
allied_deadBBQ = image("allied_deadBBQ")
for i = 1, 4 do _G["allied_buringMan" .. i] = image("allied_buringMan" .. i) end
local drawn = {}
local tint = 1
love = { graphics = { setColor = function(r, g, b, a) tint = (r == 0 and a or 1) end,
  draw = function(img, x, y, a, sx) drawn[#drawn + 1] = { name = img.name, x = x, y = y, a = a, sx = sx, shadow = tint < 1 } end } }
player = { deployedTroops = {}, deployedVehicles = {}, explosions = {}, endLine = 4000,
  groundType = { { name = "wood", cover = 50, x = 1000, y = 200, width = 200, length = 150 }, { name = "dirt", cover = 10, x = 0, y = 0, width = 50, length = 50 },
    { name = "wood", cover = 40, x = 2000, y = 100, width = 90, length = 300, cheeseID = 77 }, { name = "concrete", cover = 75, x = 2500, y = 300, width = 100, length = 100 },
    { name = "wood", cover = 30, x = 3000, y = 100, width = 60, length = 120 } },
  buildings = { { name = "boxCar", x = 2045, y = 250, cheeseID = 77 } } }
--RUNTIMES--
local C = QM.Civilians
local hs = C.houses()
check(#hs == 1 and hs[1].x == 1000, "a house's floor is a building; a boxcar's, a truck's, a bunker's and a dirt patch are not")
player.groundType[#player.groundType + 1] = { name = "wood", cover = 40, x = 3500, y = 200, width = 235, length = 200 }
check(#C.houses() == 2, "a ruin's floor (wood of 40, no boxcar) is a building")
table.remove(player.groundType)
campaign = false
QM.Where = { campaign = function() return campaign end, check = function(w) return campaign and w.ok and true or nil end }
local made = {}
QM.Waves = { soldier = function(unit, x, y, class) local s = { unit = unit, x = x, y = y, class = class } made[#made + 1] = s return s end }
local events = {}
for _, name in ipairs({ "civilian_hit", "civilian_killed", "civilian_revealed" }) do
  QM.Events.on(name, function(c, by, n) events[#events + 1] = { name = name, c = c, by = by, n = n } end)
end
local looks = { { id = "man", frames = { idle = "civIdle", scared = "civScared", pinned = "civPinned", dead = "civDead" } },
  { id = "woman", weight = 0, frames = { idle = "civIdle" } }, { id = "nobody", frames = { scared = "civScared" } } }
QM.Data.apply("example_mod", { civilians = {
  { count = { 3, 3 }, looks = looks, penalty_xp = 10 },
  { count = 5, where = { ok = true }, looks = looks } } })
check(#C.groups == 2 and #C.groups[1].looks == 2, "two groups; the look with no idle left out")

-- A battle: the first group only (the second's where holds only in the Campaign).
QM.Events.emit("battle_start")
local list = C.list()
check(#list == 3, "three on the map: " .. #list)
for _, c in ipairs(list) do
  check(c.look == "man" and c.x == 1060 and c.y == 260 and c.health == 100, "inside the house, as the man")
end
check(player.qmCivSpawned == 1, "spawned once")
QM.Events.emit("battle_start")
check(#C.list() == 3, "a loaded battle keeps its civilians")

-- They wait, then wander near where they started, walking.
for _ = 1, 50 do neutralsUpdate(0.1) end
local c1 = list[1]
check(c1.moving == true or (c1.x ~= 1060 or c1.y ~= 260), "wandering")
drawn = {}
__qm_civ_draw()
check(#drawn == 6 and drawn[2].sx == 0.5, "three drawn with their shadows, at half size as the game's soldiers")
check(drawn[1].shadow and not drawn[2].shadow and drawn[1].name == drawn[2].name
  and drawn[1].x == drawn[2].x + 2 and drawn[1].y == drawn[2].y + 2, "the soldiers' shadow, 2 px down and right")
check(drawn[2].name == "idle", "they walk in their idle frame, as soldiers do: " .. drawn[2].name)

-- A missed shot along their row: the first on the line is hit (stray 30 against a roll of 10).
for _, c in ipairs(list) do c.x, c.y, c.tx, c.ty, c.wait = 1060 + _ * 10, 260, 1060 + _ * 10, 260, 99 end
local s = { faction = "allied", x = 500, y = 260, health = 100, xp = 50 }
local t = { faction = "axis", x = 1300, y = 260, health = 100 }
player.deployedTroops = { s, t }
roll = 10
soldierMissed(1, 2)
check(calls[#calls] == "missed", "the game's own soldierMissed still runs")
check(list[1].health == 65 and list[2].health == 100, "the first on the line hit for 35: " .. list[1].health)
check(events[1] and events[1].name == "civilian_hit" and events[1].by == s and events[1].n == 35, "civilian_hit")
check(list[1].fear > 0 and list[2].fear > 0, "scared")
check(list[1].pin == 5 and list[2].pin == 5, "close to the hit, they drop: " .. tostring(list[1].pin))
check(bloods == 1, "blood")
local x1 = list[1].x
neutralsUpdate(0.1)
drawn = {}
__qm_civ_draw()
check(drawn[2].name == "pinned" and list[1].x == x1, "pinned, where it is: " .. tostring(drawn[2].name))
for _ = 1, 52 do neutralsUpdate(0.1) end
drawn = {}
__qm_civ_draw()
check(list[1].pin == nil and drawn[2].name == "scared", "then up and running: " .. tostring(drawn[2].name))

-- A hit on the target hurts no one.
local before = list[2].health
soldierHit(1, 2)
check(list[2].health == before and calls[#calls] == "hit", "a hit only scares")

-- Killed by a stray: the shooter loses his XP.
for _, c in ipairs(list) do c.x, c.y, c.tx, c.ty, c.wait = 1060 + _ * 10, 260, 1060 + _ * 10, 260, 99 end
list[1].health = 5
soldierMissed(1, 2)
check(list[1].dead == true, "dead")
local k = events[#events]
check(k.name == "civilian_killed" and k.by == s and k.n == "shot", "civilian_killed, by the shooter")
check(s.xp == 40 and texts[#texts] == "-10 XP", "penalty: " .. s.xp)

-- A vehicle's machine gun misses too.
player.deployedVehicles = { { x = 500, y = 260 } }
roll = 100
soldierMissed2(1, 2)
check(calls[#calls] == "missed2", "the game's soldierMissed2 runs")

-- An explosion among them: inside half its blast, killed; by its maker.
roll = 10
createExplosion("mineExplosion", 1080, 260, s)
check(list[2].dead == true and list[3].dead == true, "the blast kills them")
check(events[#events].name == "civilian_killed" and events[#events].by == s, "killed by the explosion's maker")
drawn = {}
__qm_civ_draw()
check(#drawn == 3 and drawn[1].name == "dead" and not drawn[1].shadow, "the dead drawn, with their dead frame and no shadow")

-- A new map: none, then a new battle's.
mapReset()
check(#C.list() == 0 and player.qmCivSpawned == nil, "mapReset clears them")
campaign = true
QM.Events.emit("battle_start")
check(#C.list() == 8, "a Campaign battle the second group's where holds: " .. #C.list())

-- A hidden fighter shows himself when the player's soldier comes near.
C.add("hidden_mod", { { count = 0, looks = looks, hidden = { unit = "volks", class = "gunner", chance = 100, range = 250 } } })
local h = C.spawn(2000, 300, "hidden_mod")
check(h and h.hidden == true, "hidden")
s.x, s.y = 1900, 300
roll = 10
neutralsUpdate(0.1)
check(h.gone == true and #made == 1 and made[1].unit == "volks" and made[1].class == "gunner" and made[1].x == 2000, "revealed as a volks gunner")
check(events[#events].name == "civilian_revealed" and events[#events].by == made[1], "civilian_revealed")

-- Air bursts hurt them; scare moves them away.
local a = C.spawn(3000, 400)
airBurst(3000, 400)
check(a.health < 100 and a.fear > 0, "an air burst")
local b = C.spawn(3500, 400)
C.scare(3400, 400, 300)
check(b.tx > 3500, "runs away from the noise")
check(C.spawn(1, 1, "no_such_mod") == nil, "no group, no civilian")

-- Fire: in its reach hurt and set alight; burning, in the soldiers' burning frames, no shadow.
for _, c in ipairs(C.list()) do c.gone = true end
local f = C.spawn(2600, 400)
player.fire = { { x = 2600, y = 420, size = 1 } }
roll = 10
local hits, blood0 = #events, bloods
neutralsUpdate(1)
check(f.burn == true and f.health < 90, "burning: " .. f.health)
check(events[hits + 1].name == "civilian_hit" and events[hits + 1].n == 10 and events[hits + 1].by == nil, "fire hurts, by no one")
drawn = {}
__qm_civ_draw()
check(#drawn == 1 and drawn[1].name == "allied_buringMan" .. f.bf and drawn[1].sx == 0.5, "the soldiers' burning frame: " .. tostring(drawn[1] and drawn[1].name))
check(bloods == blood0, "fire draws no blood: " .. bloods)
f.health = 1
for _ = 1, 10 do neutralsUpdate(0.1) end
check(f.dead and f.bbq and not f.burn, "burnt to death")
check(events[#events].name == "civilian_killed" and events[#events].n == "fire" and events[#events].by == nil, "killed by fire")
drawn = {}
__qm_civ_draw()
check(drawn[1].name == "allied_deadBBQ", "the soldiers' burnt body: " .. drawn[1].name)
player.fire = {}

-- A flamethrower's flame sets one alight; its death costs the flamer.
local flamer = { faction = "allied", x = 3000, y = 600, health = 100, xp = 30, flaming = 1, pinned = 0, onFire = 0 }
player.deployedTroops = { flamer }
function coneOfVision(a, b) return b.x > a.x end
local g = C.spawn(3200, 600)
local behind = C.spawn(2900, 600)
neutralsUpdate(0.1)
check(g.burn and not behind.burn, "in the cone, alight; behind, not")
flamer.flaming = 0
g.health = 1
for _ = 1, 10 do neutralsUpdate(0.1) end
check(g.dead and g.bbq and flamer.xp == 20, "the flamer pays: " .. flamer.xp)

-- A body in a fire burns.
local body = C.spawn(3400, 200)
body.dead = true
player.fire = { { x = 3400, y = 210, size = 0.5 } }
neutralsUpdate(1)
check(body.bbq == true, "a body in the fire burns")
player.fire = {}

-- A group's chance: with the dice at 50, one at 40 in 100 stays away, one at 60 comes.
roll, campaign = 50, false
QM.Data.apply("other_mod", { civilians = { { count = 2, chance = 40, looks = looks }, { count = 4, chance = 60, looks = looks } } })
C.populate()
check(#C.list() == 7, "the first group's three and the second chance's four: " .. #C.list())
done()
"#,
    );
}

/// A TOML value as a Lua table literal.
fn lua_of(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => format!("{s:?}"),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Array(a) => format!(
            "{{ {} }}",
            a.iter().map(lua_of).collect::<Vec<_>>().join(", ")
        ),
        toml::Value::Table(t) => format!(
            "{{ {} }}",
            t.iter()
                .map(|(k, v)| format!("[{k:?}] = {}", lua_of(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        toml::Value::Datetime(d) => format!("{:?}", d.to_string()),
    }
}

/// The map types' plan is the same in Lua (the game builds from it) and in Rust (the Mod
/// Engine's preview draws it), for every layout, on many seeds.
#[test]
fn map_type_plans_match() {
    let types = [
        r#"
length = 9000
roads = [{ kind = "cobble", count = 2 }, { count = 1, from = 3000, to = 4000 }]
buildings = [
  { object = "smallHouse", count = 7, layout = "rows", gap = 30 },
  { object = "germanBuilding", count = 5, layout = "blocks", from = 5000, street = "dirt" },
  { object = "tent", count = 6, gap = 20 },
]
rooftops = { chance = 60 }
"#,
        r#"
buildings = [
  { object = "cityBlock", count = 30, layout = "blocks", street = "none", street_width = 40 },
  { object = "barn", count = 4, layout = "rows", rows = [100, 360, 620], from = 9000 },
  { object = "manor", count = 3 },
]
rooftops = { chance = 100, on = ["barn", "manor"] }
"#,
        r#"
length = 4000
roads = [{ count = 9 }]
buildings = [{ object = "church", count = 6 }, { object = "ruins", count = 12, layout = "rows", rows = [300] }]
rooftops = {}
"#,
        r#"
length = 11000
roads = [{ kind = "cobble", along = true, count = 2, from = 0, to = 3000 }, { along = true, rows = [360], from = 9000 }, { count = 2, from = 600, to = 2800 }]
buildings = [
  { object = "smallHouse", count = 20, layout = "blocks", from = 3200, to = 8800, cross_streets = true, section = 2, vacant = 20 },
  { object = "tinyHouse", count = 9, layout = "rows", rows = [150, 570], from = 9000, vacant = 40 },
  { object = "ruins", count = 6, gap = 250, vacant = 50 },
]
rooftops = { chance = 50 }
"#,
        r#"
length = 10000
roads = [{ kind = "cobble", along = true, rows = [360], from = 0, to = 2000 }]
buildings = [
  { object = ["smallHouse", "tinyHouse", "bigHouse"], count = 18, layout = "blocks", from = 2200, to = 6000, cross_streets = true, section = 2, vacant = 15 },
  { object = ["bigHouse", "smallHouse"], count = 8, layout = "rows", rows = [140, 580], from = 6200, to = 9000, gap = 80 },
  { object = ["tinyHouse", "workshop"], count = 5, vacant = 20 },
  { object = ["cityBlock"], count = 1, from = 9000 },
]
rooftops = { chance = 50, on = ["smallHouse", "bigHouse"] }
"#,
        r#"
length = 5000
buildings = [
  { object = "workshop", count = 9, layout = "blocks", rows = [90, 270, 450], from = 300, to = 1080, section = 3, gap = 0, street = "none" },
  { object = ["workshop", "tinyHouse"], count = 6, layout = "blocks", rows = [200, 520], from = 1400, gap = 4, vacant = 20 },
]
"#,
    ];
    let mut body = String::from("--RUNTIMES--\nlocal M = QM.Maps\nlocal n = 0\n");
    for (ti, src) in types.iter().enumerate() {
        let value: toml::Value = toml::from_str(src).unwrap();
        let def: qm_schema::faction::maps::MapTypeDef = value.clone().try_into().unwrap();
        body.push_str(&format!("local t{ti} = {}\n", lua_of(&value)));
        for seed in [1i64, 2, 3, 77, 4242, 99_999, 2_147_483_646, -5] {
            let p = qm_schema::faction::maps::plan(&def, seed, None);
            let roads: Vec<String> = p
                .roads
                .iter()
                .map(|r| format!("{}@{},{},{},{}", r.kind, r.x, r.y, r.length, r.along))
                .collect();
            let spots: Vec<String> = p
                .crossings
                .iter()
                .chain(p.lots.iter())
                .map(|c| format!("{},{},{},{}", c.x, c.y, c.w, c.l))
                .collect();
            let buildings: Vec<String> = p
                .buildings
                .iter()
                .map(|b| format!("{}@{},{}", b.object, b.x, b.y))
                .collect();
            let roofs: Vec<String> = p.rooftops.iter().map(|i| (i + 1).to_string()).collect();
            let want = format!(
                "{}|{}|{}|{}|{}",
                roads.join(" "),
                buildings.join(" "),
                roofs.join(" "),
                spots.join(" "),
                p.dropped
            );
            body.push_str(&format!(
                r#"do
  local p = M.plan(t{ti}, {seed})
  local r, b, f, c = {{}}, {{}}, {{}}, {{}}
  for _, x in ipairs(p.roads) do r[#r + 1] = x.kind .. "@" .. x.x .. "," .. x.y .. "," .. x.length .. "," .. tostring(x.along == true) end
  for _, x in ipairs(p.crossings) do c[#c + 1] = x.x .. "," .. x.y .. ",0,0" end
  for _, x in ipairs(p.lots) do c[#c + 1] = x.x .. "," .. x.y .. "," .. x.w .. "," .. x.l end
  for _, x in ipairs(p.buildings) do b[#b + 1] = x.object .. "@" .. x.x .. "," .. x.y end
  for _, x in ipairs(p.rooftops) do f[#f + 1] = tostring(x) end
  local got = table.concat(r, " ") .. "|" .. table.concat(b, " ") .. "|" .. table.concat(f, " ") .. "|" .. table.concat(c, " ") .. "|" .. p.dropped
  check(got == {want:?}, "type {ti} seed {seed}: " .. got)
  n = n + #p.buildings
end
"#
            ));
        }
    }
    body.push_str("check(n > 100, \"plans with buildings: \" .. n)\ndone()\n");
    run(&["events_runtime.lua", "maps_runtime.lua"], &body);
}

/// Map type groups: members put down by count, spacing, scale and edge weights; near-rules to
/// other groups and the map's roads; children round their parents; the same seed gives the same
/// map and one group's change leaves another's spots; groups never touch the game's random
/// numbers; a group's buffs are held by what it put down; a report of what didn't fit.
#[test]
fn map_groups() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "buffs_runtime.lua",
            "map_runtime.lua",
            "maps_runtime.lua",
            "mapgroups_runtime.lua",
        ],
        r##"
local state = 1
local draws = 0
love = { math = {
    random = function(a, b)
      draws = draws + 1
      state = (state * 48271) % 2147483647
      if a == nil then return state / 2147483647 end
      if b == nil then a, b = 1, a end
      return a + state % (b - a + 1)
    end,
    setRandomSeed = function(s) state = (s % 2146483646) + 1 end,
    getRandomState = function() return tostring(state) end,
    setRandomState = function(s) state = tonumber(s) end },
  graphics = { newImage = function(path) return { file = path, getWidth = function() return 100 end, getHeight = function() return 60 end } end } }
function randNbr(n) return love.math.random(1, n) end
local function img(w, h) return { getWidth = function() return w end, getHeight = function() return h end } end
crate1 = img(60, 60)
bg = img(10, 10)
cobbleRoad = img(120, 600)
function mapSanity() return true end
function roadClear() end
function deleteRelatedCover() end
function buffer() end
function buffUpdate() end
local function fresh()
  player = { gameType = 1, gainz = 1, endLine = 6000, groundType = {}, deco = {}, placeables = {}, buildings = {},
    forest = {}, rocks = {}, leaves = {}, bgPatch = {}, road = {}, lootables = {}, deployedTroops = {},
    deployedVehicles = {}, skill = {}, bc = {} }
end
fresh()
--RUNTIMES--
local Mt, G = QM.Maps, QM.Maps.Groups

-- The pieces: random numbers, the weight curve, Poisson-disc spacing.
local r1, r2 = G.random(G.seed_of(7, "a:b")), G.random(G.seed_of(7, "a:b"))
check(r1.float() == r2.float() and r1.int(10) == r2.int(10), "the same seed, the same numbers")
check(G.factor(10, 1) == 10 and G.factor(-10, 1) == 0 and G.factor(0, 1) == 1 and G.factor(5, 0) == 1, "weights")
local pts = G.poisson(G.random(3), 0, 0, 3000, 720, 50, 90, 100000)
local close, sum = false, 0
for i, q in ipairs(pts) do
  local best = 1e9
  for j, o in ipairs(pts) do
    if i ~= j then
      local d = math.sqrt((q[1] - o[1]) ^ 2 + (q[2] - o[2]) ^ 2)
      if d < 50 - 1e-6 then close = true end
      if d < best then best = d end
    end
  end
  sum = sum + best
end
check(#pts > 300 and not close, "Poisson-disc: " .. #pts .. " points, none closer than the spacing")
local mean = sum / #pts
check(mean >= 50 and mean <= 90, "mean nearest neighbour within the spacing: " .. mean)
check(Mt.size().height == 720 and Mt.size().length == 6000 and Mt.size().start == 600, "the map's size from one place")

-- A buff the woods hold.
QM.Buffs.define("t:woods", { time = "lasting", stealth = 10, aura = { radius = 50, targets = "all" } })

local woods = { name = "Woods", length = 6000,
  roads = { { kind = "cobble", count = 1, from = 3000, to = 3001 } },
  groups = {
    trees = { members = { { id = "oak", tree = 2, weight = 3 }, { id = "pine", tree = 9 } },
      count = 60, spacing = { min = 70, max = 140 }, scale = { average = 1, min = 0.8, max = 1.2 },
      near = { { group = "roads", weight = -10, range = 150 } }, buffs = { "t:woods" },
      children = { undergrowth = { members = { { rock = 2 } }, per_parent = { min = 1, max = 2 },
        parent_distance = { min = 30, max = 70 }, spacing = 20 } } },
    banks = { members = { { as = "decal", image = "dirt2" } }, density = 20, edge_weight = 10, centre_weight = -10,
      edge_distance = { min = 10 }, spacing = 30, overlap = true },
    crates = { members = { { object = "prop" } }, count = 10, spacing = 100, rotation = 0,
      near = { { group = "trees", weight = 10, range = 120 } } },
  } }
QM.Data.apply("ex", { map_types = { woods = woods } })
local t = Mt.types["ex:woods"]
check(t and t.groups.trees.members[1].named and not t.groups.banks.members[1].named, "members named by id or by place")

-- The game's random numbers: the same draws with and without the groups.
local function build(seed, tt)
  fresh()
  love.math.setRandomSeed(1)
  local before = draws
  Mt.build(tt, seed)
  return draws - before
end
local plain = {}
for k, v in pairs(t) do plain[k] = v end
plain.groups = nil
local d_plain = build(42, plain)
local road_x = player.road[1] and player.road[1].x
local game_trees = #player.forest
local d_groups = build(42, t)
check(player.road[1] and player.road[1].x == road_x, "the roads where they were")
-- Objects are built through QM.Map, whose builders may roll the game's dice; trees, rocks and
-- decals never do. Only crates here call QM.Map.
local G_report = G.report()
local by = {}
for _, r in ipairs(G_report) do by[r.group] = r end

-- What each group put down.
local trees, rocks, banks, crates = {}, {}, {}, {}
for _, e in ipairs(player.forest) do if e.qmMapGroup == "ex:woods:trees" then trees[#trees + 1] = e end end
for _, e in ipairs(player.rocks) do if e.qmMapGroup == "ex:woods:trees:undergrowth" then rocks[#rocks + 1] = e end end
for _, e in ipairs(player.deco) do if e.qmMapGroup == "ex:woods:banks" then banks[#banks + 1] = e end end
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex:woods:crates" then crates[#crates + 1] = e end end
check(#trees == 60 and by["ex:woods:trees"].placed == 60, "sixty trees: " .. #trees)
local oaks, named = 0, 0
for _, e in ipairs(trees) do
  if e.type == 2 then oaks = oaks + 1 end
  if e.qmId == "ex:oak" or e.qmId == "ex:pine" then named = named + 1 end
  check(e.x >= 600, "the start kept clear")
end
check(oaks > 30 and oaks < 60 and named == 60, "oaks three to one: " .. oaks)
-- Spacing within the group.
local tight = false
for i = 1, #trees do for j = i + 1, #trees do
  if (trees[i].x - trees[j].x) ^ 2 + (trees[i].y - trees[j].y) ^ 2 < 70 * 70 - 1 then tight = true end
end end
check(not tight, "no two trees closer than 70")
-- Scale: oaks are radius 65 at the game's size; 0.8 to 1.2 of it.
local bad_scale = false
for _, e in ipairs(trees) do
  if e.type == 2 and (e.radius < 65 * 0.8 - 0.01 or e.radius > 65 * 1.2 + 0.01) then bad_scale = true end
end
check(not bad_scale, "scaled within min and max")
-- The road: no tree within 150 of it (weight -10 is a hard rule).
local rx = player.road[1].x
local near_road = false
for _, e in ipairs(trees) do if math.abs(e.x - rx) < 150 + 60 then near_road = near_road or math.abs(e.x - rx) < 150 - 60 end end
check(not near_road, "kept off the road")
-- Children round their parents.
check(#rocks >= 60 and #rocks <= 120, "one or two rocks a tree: " .. #rocks)
local far = false
for _, k in ipairs(rocks) do
  local best = 1e9
  for _, e in ipairs(trees) do best = math.min(best, math.sqrt((k.x - e.x) ^ 2 + (k.y - e.y) ^ 2)) end
  if best > 70 + 0.01 then far = true end
end
check(not far, "each rock within 70 of a tree")
-- Edge bands: the banks hug the top and bottom.
local mid, edge = 0, 0
for _, e in ipairs(banks) do
  if e.y > 240 and e.y < 480 then mid = mid + 1 else edge = edge + 1 end
  check(e.y >= 10 and e.y <= 710, "edge distance kept")
end
check(#banks > 50 and mid * 10 < #banks, "centre weight -10: under a tenth in the middle third, " .. mid .. " of " .. #banks)
-- Crates: within 120 of a tree (near weight 10, a hard rule).
check(#crates > 0, "crates: " .. #crates)
local lonely = false
for _, c in ipairs(crates) do
  local best = 1e9
  for _, e in ipairs(trees) do best = math.min(best, math.sqrt((c.x - e.x) ^ 2 + (c.y - e.y) ^ 2)) end
  if best > 120 + 60 then lonely = true end
end
check(not lonely, "every crate near a tree")

-- The same seed, the same map; one group's count changed leaves another's trees.
local function spots(list, group)
  local out = {}
  for _, e in ipairs(player[list]) do if e.qmMapGroup == group then out[#out + 1] = math.floor(e.x) .. "," .. math.floor(e.y) end end
  return table.concat(out, " ")
end
local first = spots("forest", "ex:woods:trees")
build(42, t)
check(spots("forest", "ex:woods:trees") == first, "the same seed, the same trees")
build(43, t)
check(spots("forest", "ex:woods:trees") ~= first, "another seed, other trees")
local banks_before
build(42, t)
banks_before = spots("deco", "ex:woods:banks")
t.groups.crates.count = 3
build(42, t)
check(spots("deco", "ex:woods:banks") == banks_before, "the crates' count leaves the banks")
t.groups.crates.count = 10

-- The group's buff: held by its trees; a soldier among them gets it.
build(42, t)
local tree1 = nil
for _, e in ipairs(player.forest) do if e.qmMapGroup == "ex:woods:trees" then tree1 = e break end end
local scout = { x = tree1.x + 10, y = tree1.y, faction = "allied", spec = "scout", health = 100, dead = 0, buff = {}, weapon = {} }
player.deployedTroops = { scout }
QM.Buffs.hold_all()
local has = false
for _, bf in ipairs(scout.buff) do if bf.qmBuff == "t:woods" then has = true end end
check(has, "among the group's trees, its buff")
-- A member's own buff: held by its pieces only.
QM.Buffs.define("t:pine_scent", { time = "lasting", pin_resist = 1, aura = { radius = 40, targets = "all" } })
t.groups.trees.members[2].buffs = { "t:pine_scent" }
build(42, t)
local pine, oak
for _, e in ipairs(player.forest) do
  if e.qmMapGroup == "ex:woods:trees" then
    if e.type == 9 and not pine then pine = e elseif e.type == 2 and not oak then oak = e end
  end
end
local by_pine = { x = pine.x + 5, y = pine.y, faction = "allied", spec = "scout", health = 100, dead = 0, buff = {}, weapon = {} }
local by_oak = { x = oak.x + 5, y = oak.y, faction = "allied", spec = "scout", health = 100, dead = 0, buff = {}, weapon = {} }
player.deployedTroops = { by_pine, by_oak }
QM.Buffs.hold_all()
local function holds2(d, n) for _, bf in ipairs(d.buff) do if bf.qmBuff == n then return true end end return false end
local oak_near_pine = false
for _, e in ipairs(player.forest) do
  if e.type == 9 and (e.x - by_oak.x) ^ 2 + (e.y - by_oak.y) ^ 2 <= 1600 then oak_near_pine = true end
end
check(holds2(by_pine, "t:pine_scent") and (oak_near_pine or not holds2(by_oak, "t:pine_scent")), "a member's buff, by its pieces only")
-- The battle resumed after a restart: the buffs are defined anew, the map comes from the save.
QM.Buffs.define("t:pine_scent", { time = "lasting", pin_resist = 1, aura = { radius = 40, targets = "all" } })
QM.Buffs.objects_changed()
QM.Buffs.hold_all()
check(not holds2(by_pine, "t:pine_scent"), "a new definition knows no group")
QM.Events.emit("game_loaded", "save.lua")
QM.Buffs.hold_all()
check(holds2(by_pine, "t:pine_scent"), "held again from the save")
t.groups.trees.members[2].buffs = nil

-- Marked areas: listed, and their effects held by whoever is inside.
QM.Buffs.define("t:wet", { time = "lasting", move_bonus = -30 })
local marsh = { length = 4000, groups = { pools = { members = { { as = "decal", image = "dirt1" } }, count = 5, spacing = 300,
  overlap = true, mark = { kind = "water", radius = 50, effects = { "t:wet" } } },
  cliffs = { members = { { rock = 3 } }, count = 3, spacing = 300, mark = { kind = "impassable" } } } }
QM.Data.apply("ex3", { map_types = { marsh = marsh } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex3:marsh"], 9)
local water, cliffs = Mt.areas("water"), Mt.areas("impassable")
check(#water == 5 and #cliffs == 3 and #Mt.areas() == 8, "areas listed by kind: " .. #water .. " " .. #cliffs)
check(water[1].r == 50 and cliffs[1].box and cliffs[1].group == "ex3:marsh:cliffs", "a circle, and a box from what stands there")
local wader = { x = water[1].x + 20, y = water[1].y, faction = "axis", spec = "rifle", health = 100, dead = 0, buff = {}, weapon = {} }
local dry = { x = water[1].x + 500, y = water[1].y, faction = "axis", spec = "rifle", health = 100, dead = 0, buff = {}, weapon = {} }
player.deployedTroops = { wader, dry }
QM.Buffs.hold_all()
local function holds(d, n) for _, bf in ipairs(d.buff) do if bf.qmBuff == n then return true end end return false end
check(holds(wader, "t:wet") and not holds(dry, "t:wet"), "inside the water, wet; outside, not")
wader.x = dry.x
QM.Buffs.hold_all()
check(not holds(wader, "t:wet"), "out of it, dry again")
player.qmGroupBuffs = { { buff = "t:wet", group = "ex3:marsh:pools" } }
Mt.build(plain, 1)
check(#Mt.areas() == 0, "a new map, no old areas")
check(player.qmGroupBuffs == nil, "nor its groups' buffs")

-- Spans: the pieces of a line from edge to edge.
local sp = G.span_pieces(720, 200, "top", "inside", "edges")
check(#sp == 4 and sp[1][1] == 100 and math.abs(sp[4][1] - 620) < 1e-6 and sp[4][2] == 1, "edges: three whole, the last whole too, ending at the edge")
sp = G.span_pieces(720, 200, "top", "inside", "scale")
check(#sp == 4 and math.abs(sp[1][2] - 0.9) < 1e-6 and math.abs(sp[4][1] - 630) < 1e-6, "scale: four, each 0.9")
sp = G.span_pieces(720, 200, "centre", "overflow")
check(#sp == 4 and math.abs(sp[1][1] - 60) < 1e-6, "overflow from the centre: past both edges by 40")
-- A town: two roads across, one along with a junction piece where they cross, crates along it.
dirtRoad = img(90, 1217)
local town = { length = 5000, groups = {
  streets = { span = "across", road = "dirt", count = 2, spacing = 800, area = { from = 1000, to = 4500 } },
  high_street = { span = "along", road = true, members = { { id = "sq", as = "decal", image = "dirt1" } }, junction = "sq",
    area = { top = 300, bottom = 420 } },
  shops = { members = { { object = "prop" } }, along = { group = "high_street", side = "both", setback = { min = 10, max = 10 }, gap = 30 },
    count = 12 } } }
QM.Data.apply("ex4", { map_types = { town = town } })
fresh()
player.endLine = 5000
-- Trees the map's own keys left: those on the road along the map go.
for y = 250, 470, 10 do table.insert(player.forest, { type = 3, x = 100, y = y, radius = 40 }) end
Mt.build(Mt.types["ex4:town"], 3)
local street = player.qmRoadsAlong[1][3]
local on_street, kept = 0, 0
for _, e in ipairs(player.forest) do
  if e.x == 100 then
    if math.abs(e.y - street) < 45 then on_street = on_street + 1 else kept = kept + 1 end
  end
end
check(on_street == 0 and kept > 5, "trees on the road along the map cleared, the rest kept: " .. on_street .. " " .. kept)
local across, along_n, cross = 0, 0, player.qmCrossings and #player.qmCrossings or 0
for _, e in ipairs(player.road) do
  if e.qmMapGroup == "ex4:town:streets" then across = across + 1 end
  if e.qmMapGroup == "ex4:town:high_street" then along_n = along_n + 1 end
end
check(across == 2 and along_n >= 1, "two roads across of one piece each, one along: " .. across .. " " .. along_n)
check(cross == 2 and #player.qmRoadsAlong == 1, "two crossings, one road along: " .. cross)
local squares = 0
for _, e in ipairs(player.deco) do if e.qmMapMember == "ex4:town:high_street:sq" then squares = squares + 1 end end
check(squares == 2, "a junction piece at each crossing: " .. squares)
local shops = {}
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex4:town:shops" then shops[#shops + 1] = e end end
local ry = player.qmRoadsAlong[1][3]
local on_road = false
for _, e in ipairs(shops) do if math.abs(e.y - ry) < 45 + 30 - 1 then on_road = true end end
local above, below = 0, 0
for _, e in ipairs(shops) do if e.y < ry then above = above + 1 else below = below + 1 end end
check(#shops == 12 and not on_road, "twelve shops beside the high street, none on it: " .. #shops)
check(above == 6 and below == 6, "both sides by turns: " .. above .. " " .. below)
local rep4 = G.report()
check(rep4[1].group == "ex4:town:high_street" or rep4[1].group == "ex4:town:streets", "spans first")
-- A marked span: one area a line, the whole of it.
local river = { length = 3000, groups = { river = { span = "across", count = 1, width = 120, area = { from = 1500, to = 1600 },
  members = { { as = "decal", image = "dirt1" } }, mark = { kind = "water" } } } }
QM.Data.apply("ex5", { map_types = { river = river } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex5:river"], 2)
local wa = Mt.areas("water")
check(#wa == 1 and wa[1].box and wa[1].box[2] == 0 and wa[1].box[4] == 720 and wa[1].box[3] - wa[1].box[1] == 120, "the river's area: the whole line")
for _, r in ipairs(rep4) do
  if r.group == "ex4:town:streets" then check(r.wanted == 2 and r.placed == 2, "a span reports its lines: " .. r.placed) end
end

-- Bending paths: the helpers.
local straight = G.path_points(G.random(1), 720, 300, 0, 100, 600, 200)
check(#straight == 2, "no curve: a straight line")
local bent = G.path_points(G.random(5), 4000, 360, 8, 150, 570, 90)
local lo_o, hi_o, mono = math.huge, -math.huge, true
for i, q in ipairs(bent) do
  lo_o, hi_o = math.min(lo_o, q[2]), math.max(hi_o, q[2])
  if i > 1 and q[1] <= bent[i - 1][1] then mono = false end
end
check(mono and bent[#bent][1] == 4000 and lo_o >= 150 and hi_o <= 570 and hi_o - lo_o > 40,
  "curve 8: it wanders (" .. math.floor(lo_o) .. " to " .. math.floor(hi_o) .. "), on to the end, within its bounds")
local cx = G.crossings({ { 0, 0 }, { 10, 10 } }, { { 0, 10 }, { 10, 0 } })
check(#cx == 1 and math.abs(cx[1][1] - 5) < 1e-9, "two lines cross once, in the middle")
local ap = G.segment_pieces({ { 0, 0 }, { 450, 0 } }, 200)
check(#ap == 3 and ap[3][1] == 350 and ap[1][3] == 0, "pieces along: two whole, the last moved back to end at the end")
ap = G.segment_pieces({ { 0, 0 }, { 200, 0 }, { 200, 200 }, { 200, 300 } }, 200, false, true)
check(#ap == 3 and ap[2][1] == 200 and ap[2][2] == 100 and math.abs(ap[2][3] - math.pi / 2) < 1e-9 and ap[3][2] == 200,
  "segment by segment, each turned along its own; the short last one kept off its fixed end")
ap = G.segment_pieces({ { 0, 0 }, { 50, 0 }, { 250, 0 } }, 200, false, false)
check(ap[1][1] == -50, "a short first segment at the map's edge runs past it: " .. ap[1][1])
ap = G.segment_pieces({ { 0, 0 }, { 0, 150 } }, 200, false, true)
check(ap[1][2] == 50, "one short segment fixed at its end: the piece ends there: " .. ap[1][2])
-- Rough ends lie over each other and past the line's ends, but not past a junction.
ap = G.segment_pieces({ { 0, 0 }, { 450, 0 } }, 200, false, false, 50)
check(#ap == 3 and ap[1][1] == 75 and ap[2][1] == 225 and ap[3][1] == 375, "overlapping by the rough ends")
ap = G.segment_pieces({ { 0, 0 }, { 450, 0 } }, 200, true, true, 50)
check(ap[1][1] == 100 and ap[2][1] == 225 and ap[3][1] == 350, "and kept off the junctions")
ap = G.segment_pieces({ { 0, 0 }, { 0, 150 } }, 200, false, true, 50)
check(#ap == 1 and ap[1][2] == 50, "a short line's one piece too")
ap = G.segment_pieces({ { 0, 0 }, { 0, 150 } }, 200, true, false)
check(ap[1][2] == 100, "fixed at its start: it starts there")
check(math.abs(G.path_distance({ { 0, 0 }, { 100, 0 } }, 50, 30) - 30) < 1e-9, "distance to a line")
local pb = G.path_boxes({ { 0, 0 }, { 300, 0 } }, 90, 100)
check(#pb == 5 and pb[2][1] == 55 and pb[5][3] == 345, "squares along a line, step apart, one at each end: " .. #pb)
-- A bending road along the map, a lane that ends at it (a T), and one that starts and ends at
-- roads (Ls at a corner would need two ends; here a T at each end).
local bend = { length = 6000, groups = {
  main = { span = "along", road = true, curve = 7, area = { top = 300, bottom = 420 },
    members = { { id = "t", as = "decal", image = "dirt1" }, { id = "x", as = "decal", image = "dirt2" } },
    junction = { cross = "x", t = "t" } },
  lane = { span = "across", road = true, span_end = "main", count = 2, spacing = 1500, area = { from = 1000, to = 5500 } },
  houses = { members = { { object = "prop" } }, along = { group = "main", side = "right", setback = { min = 10, max = 10 }, gap = 40 },
    count = 8 } } }
QM.Data.apply("ex8", { map_types = { bend = bend } })
fresh()
player.endLine = 6000
Mt.build(Mt.types["ex8:bend"], 4)
local main_pieces, ys, turned = 0, {}, false
for _, e in ipairs(player.road) do
  if e.qmMapGroup == "ex8:bend:main" then
    main_pieces = main_pieces + 1
    ys[#ys + 1] = e.y
    if math.abs(math.deg(e.rotation) - 90) > 2 then turned = true end
  end
end
table.sort(ys)
check(main_pieces > 1 and turned and ys[#ys] - ys[1] > 20, "the main road bends: pieces turned, " .. math.floor(ys[#ys] - ys[1]) .. " px up and down")
local longest = 0
for _, q in ipairs(player.qmRoadsAlong) do longest = math.max(longest, q[2] - q[1]) end
check(#player.qmRoadsAlong > 1 and longest <= 100.01, "vehicles get its stretches, 100 or less each: " .. #player.qmRoadsAlong)
local tees, lanes_ok = 0, true
for _, c in ipairs(player.qmCrossings or {}) do if c.shape == "T" then tees = tees + 1 end end
check(tees == 2, "each lane ends at the main road in a T: " .. tees)
for _, e in ipairs(player.road) do
  if e.qmMapGroup == "ex8:bend:lane" then
    -- The game's road image is 1217 long: a lane shorter than that ends at the junction.
    local j
    for _, c in ipairs(player.qmCrossings) do if math.abs(c.x - e.x) < 1 then j = c end end
    if not (j and math.abs(e.y + 1217 / 2 - j.y) < 1) then lanes_ok = false end
  end
end
check(lanes_ok, "the lanes stop at the main road, their pieces ending at the junction")
local t_pieces = 0
for _, e in ipairs(player.deco) do
  if e.qmMapMember == "ex8:bend:main:t" then
    t_pieces = t_pieces + 1
    -- The stem points up the lane (the lane runs up from the main road): turned 180.
    check(math.abs(((math.deg(e.rotation) % 360) - 180)) < 30, "the T piece turned toward its stem: " .. math.deg(e.rotation))
  end
end
check(t_pieces == 2, "a T piece at each: " .. t_pieces)
local hs, near_road = 0, true
for _, e in ipairs(player.placeables) do
  if e.qmMapGroup == "ex8:bend:houses" then
    hs = hs + 1
    local d = G.path_distance((function()
      local pts = {}
      for i, q in ipairs(player.qmRoadsAlong) do pts[#pts + 1] = { (q[1] + q[2]) / 2, q[3] } end
      return pts
    end)(), e.x, e.y)
    if d > 200 then near_road = false end
  end
end
check(hs > 3 and near_road, "houses follow the bending road: " .. hs)
-- An L: two cut-short lanes meeting at their ends.
local corner = { length = 3000, groups = {
  top = { span = "along", road = true, count = 1, span_end = 2000, area = { top = 200, bottom = 200 },
    members = { { id = "l", as = "decal", image = "dirt1" } }, junction = { l = "l" } },
  side = { span = "across", road = true, count = 1, span_start = "top", area = { from = 2000, to = 2000 } } } }
QM.Data.apply("ex9", { map_types = { corner = corner } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex9:corner"], 1)
local ls = 0
for _, c in ipairs(player.qmCrossings or {}) do if c.shape == "L" then ls = ls + 1 end end
local lp
for _, e in ipairs(player.deco) do if e.qmMapMember == "ex9:corner:top:l" then lp = e end end
check(ls == 1 and lp ~= nil, "a corner: one L, its piece put down")
-- Arms right and down at 0; here they go left (top runs back to the start) and down: turned 90.
if lp then check(math.abs(((math.deg(lp.rotation) % 360) - 90)) < 5, "the L piece turned to its arms: " .. math.deg(lp.rotation)) end

-- Lines round another group's members: corners, towers, a gate where a road crosses.
fencePost = img(10, 50)
local walled = { length = 4000, groups = {
  road = { span = "across", road = true, count = 1, area = { from = 2000, to = 2000 } },
  yards = { members = { { object = "prop" } }, count = 1, area = { from = 1840, to = 1860, top = 340, bottom = 380 } },
  wall = { line = { around = "yards", pad = 200, tower_every = 4, pieces = { straight = "s", corner = "c", tower = "t", gate = "g" } },
    members = { { id = "s", as = "decal", image = "fencePost" }, { id = "c", as = "decal", image = "dirt1" },
      { id = "t", as = "decal", image = "dirt2" }, { id = "g", as = "decal", image = "dirt1" } } } } }
QM.Data.apply("ex10", { map_types = { walled = walled } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex10:walled"], 3)
local by_member = { s = {}, c = {}, t = {}, g = {} }
for _, e in ipairs(player.deco) do
  local id = type(e.qmMapMember) == "string" and e.qmMapMember:match("^ex10:walled:wall:(%a)$")
  if id then table.insert(by_member[id], e) end
end
check(#by_member.c == 4 and #by_member.g == 2, "four corners, a gate on each side the road crosses: " .. #by_member.c .. " " .. #by_member.g)
for _, e in ipairs(by_member.g) do check(math.abs(e.x - 2000) < 1, "the gate on the road: " .. e.x) end
local on_road = 0
for _, e in ipairs(by_member.s) do if math.abs(e.x - 2000) < 45 then on_road = on_road + 1 end end
check(on_road == 0 and #by_member.s > 10, "no fence on the road, the rest fenced: " .. #by_member.s)
local n_pieces = #by_member.s + #by_member.t
check(#by_member.t >= math.floor(n_pieces / 4) - 1 and #by_member.t > 0, "a tower every fourth piece: " .. #by_member.t .. " of " .. n_pieces)
local rw = G.report()
for _, x in ipairs(rw) do if x.group == "ex10:walled:wall" then check(x.placed == 1 and x.wanted == 1, "a line reports its lines") end end
-- Two compounds side by side: where the second's wall meets the first's, its end piece.
local pair = { length = 4000, groups = {
  yards = { members = { { object = "prop" } }, count = 2, spacing = 300, area = { from = 1800, to = 2300, top = 350, bottom = 370 } },
  wall = { line = { around = "yards", pad = 150, joins = { "wall" }, pieces = { straight = "s", ending = "e" } },
    members = { { id = "s", as = "decal", image = "fencePost" }, { id = "e", as = "decal", image = "dirt2" } } } } }
QM.Data.apply("ex11", { map_types = { pair = pair } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex11:pair"], 3)
local ends_n = 0
for _, e in ipairs(player.deco) do if e.qmMapMember == "ex11:pair:wall:e" then ends_n = ends_n + 1 end end
check(ends_n > 0, "the walls meet: end pieces where they do: " .. ends_n)
-- A member at the map's edge: its line's pieces stay on the map.
local edge = { length = 3000, groups = {
  yards = { members = { { object = "prop" } }, count = 1, area = { from = 1000, to = 1010, top = 640, bottom = 650 } },
  wall = { line = { around = "yards", pad = 60 }, members = { { as = "decal", image = "fencePost" } } } } }
QM.Data.apply("ex13", { map_types = { edge = edge } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex13:edge"], 3)
local off_map, n_edge = 0, 0
for _, e in ipairs(player.deco) do
  if e.qmMapGroup == "ex13:edge:wall" then n_edge = n_edge + 1 if e.y > 720 then off_map = off_map + 1 end end
end
check(n_edge > 0 and off_map == 0, "a line at the edge: none of it off the map: " .. n_edge .. " " .. off_map)

do
-- A railway along the map is no road for vehicles.
QM.Data.apply("ex8", { map_types = { rail = { length = 6000, groups = { line = { span = "along", road = "rail" }, lane = { span = "along", road = "dirt" } } } } })
fresh()
player.endLine = 6000
Mt.build(Mt.types["ex8:rail"], 4)
check(#player.qmRoadsAlong == 1, "one lane of two lines: " .. #player.qmRoadsAlong)
-- A bend piece where a line turns 4 degrees or more; the most it turns is 2 + 0.8 a curve.
local function bends(curve)
  QM.Data.apply("ex8", { map_types = { wavy = { length = 6000, groups = { ditch = { span = "along", curve = curve, pieces = { bend = "b" },
    members = { { id = "a", as = "decal", image = "dirt1" }, { id = "b", as = "decal", image = "dirt3" } } } } } } })
  fresh()
  player.endLine = 6000
  Mt.build(Mt.types["ex8:wavy"], 4)
  local n = 0
  for _, e in ipairs(player.deco) do if e.qmMapMember == "ex8:wavy:ditch:b" then n = n + 1 end end
  return n
end
check(bends(4) > 0 and bends(2) == 0, "bends at a curve of 4: " .. bends(4) .. ", of 2: " .. bends(2))
-- A building its builder turns keeps that turn, over the floors it laid, unless the group turns it.
function createMediumGermanBuilding(x, y)
  local quarter = randNbr(2) == 1
  local w, l = quarter and 300 or 200, quarter and 200 or 300
  local id = randNbr(9999999)
  table.insert(player.buildings, { name = "mediumGermanBuilding", x = x, y = y, rotation = quarter and math.rad(90) or 0, cheeseID = id })
  table.insert(player.groundType, { name = "concrete", x = x - w / 2, y = y - l / 2, width = w, length = l, cover = 50, radius = 0, midpoint = 0, cheeseID = id })
end
local function turns(extra, fixed)
  local g = { members = { { object = "mediumGermanBuilding" } }, count = 6 }
  for k, v in pairs(extra or {}) do g[k] = v end
  QM.Data.apply("ex8", { map_types = { town = { length = 6000, groups = not fixed and { homes = g } or nil, fixed = fixed } } })
  fresh()
  player.endLine = 6000
  Mt.build(Mt.types["ex8:town"], 4)
  local in_line, last = 0, nil
  for i, b in ipairs(player.buildings) do
    last = math.floor(math.deg(b.rotation) + 0.5)
    local f = player.groundType[i]
    if last == (f.width > f.length and 90 or 0) then in_line = in_line + 1 end
  end
  return #player.buildings - in_line, last
end
local off, n_built = turns(), #player.buildings
check(off == 0 and n_built == 6, "in line with their floors: " .. off .. " of " .. n_built .. " off")
check(turns(nil, { { object = "mediumGermanBuilding", x = 1000, y = 300 }, { object = "mediumGermanBuilding", x = 2000, y = 300 }, { object = "mediumGermanBuilding", x = 3000, y = 300 } }) == 0, "fixed ones too")
local _, turned_to = turns({ rotation = 30 })
check(turned_to == 30, "the group's rotation: " .. turned_to)
_, turned_to = turns(nil, { { object = "mediumGermanBuilding", x = 1000, y = 300, rotation = 20 } })
check(turned_to == 20, "a fixed one's rotation: " .. turned_to)
createMediumGermanBuilding = nil
end
-- Along: centred between two lines (align), right at the line where the setback leaves no
-- room (no_room widen), rows one behind another (fill).
local function ys_of(prefix)
  local out = {}
  for _, e in ipairs(player.placeables) do if type(e.qmMapGroup) == "string" and e.qmMapGroup == prefix then out[#out + 1] = e.y end end
  table.sort(out)
  return out
end
alongBox = img(60, 60)
local function twin(extra, south)
  local gs = { north = { span = "along", road = true, area = { top = 200, bottom = 200 } },
    mid = { members = { { image = "alongBox" } }, count = extra.count or 4, along = extra } }
  extra.group, extra.side, extra.count = "north", "right", nil
  if south then gs.south = { span = "along", road = true, area = { top = 520, bottom = 520 } } end
  return { length = 3000, groups = gs }
end
QM.Data.apply("ex12", { map_types = { a = twin({ align = "centre", gap = 40 }, true),
  b = twin({ setback = { min = 300, max = 300 } }, true), c = twin({ setback = { min = 300, max = 300 }, no_room = { "widen" } }, true),
  d = twin({ setback = { min = 10, max = 10 }, fill = 3, gap = 40, count = 6 }, false) } })
fresh() player.endLine = 3000
Mt.build(Mt.types["ex12:a"], 2)
local ya = ys_of("ex12:a:mid")
check(#ya == 4 and math.abs(ya[1] - 360) < 0.01 and math.abs(ya[4] - 360) < 0.01, "align centre: midway between the lines: " .. tostring(ya[1]))
fresh() player.endLine = 3000
Mt.build(Mt.types["ex12:b"], 2)
check(#ys_of("ex12:b:mid") == 0, "a setback that runs into the next line: no room")
fresh() player.endLine = 3000
Mt.build(Mt.types["ex12:c"], 2)
local yc = ys_of("ex12:c:mid")
check(#yc == 4 and math.abs(yc[1] - 275) < 0.01, "widen: right at the line's edge instead: " .. tostring(yc[1]))
fresh() player.endLine = 3000
Mt.build(Mt.types["ex12:d"], 2)
local yd = ys_of("ex12:d:mid")
check(#yd == 6 and math.abs(yd[1] - 285) < 0.01 and math.abs(yd[3] - 385) < 0.01 and math.abs(yd[5] - 485) < 0.01,
  "fill 3: rows one behind another, gap apart: " .. table.concat(yd, " "))

-- Rivers: water along them, a bridge where a road crosses (its water cut away under the deck),
-- or a ford; the old keys' trees beside it cleared. Laid either way round.
river = img(155, 1128)
local box_meet = function(a, c) return a[1] < c[3] and a[3] > c[1] and a[2] < c[4] and a[4] > c[2] end
for _, case in ipairs({ { "road", "stream" }, { "z_road", "a_stream" } }) do
  local rd, st = case[1], case[2]
  local valley = { length = 4000, groups = {
    [st] = { span = "across", river = true, count = 1, area = { from = 2000, to = 2000 }, bridge = "b",
      members = { { id = "b", as = "decal", image = "dirt2" } } },
    [rd] = { span = "along", road = true, area = { top = 360, bottom = 360 } } } }
  QM.Data.apply("ex14", { map_types = { valley = valley } })
  fresh()
  player.endLine = 4000
  table.insert(player.forest, { type = 3, x = 2010, y = 100, radius = 40 })
  Mt.build(Mt.types["ex14:valley"], 5)
  local water, deck, area = {}, nil, 0
  for _, gt in ipairs(player.groundType) do
    if gt.qmMapGroup == "ex14:valley:" .. st then
      if gt.name == "water" then water[#water + 1] = { gt.x, gt.y, gt.x + gt.width, gt.y + gt.length } area = area + gt.width * gt.length end
      if gt.name == "wood" then deck = { gt.x, gt.y, gt.x + gt.width, gt.y + gt.length } end
    end
  end
  local wet_deck = false
  for _, w in ipairs(water) do if deck and box_meet(w, deck) then wet_deck = true end end
  check(#water > 3 and deck ~= nil and not wet_deck, st .. ": water along the river, none under the bridge's deck")
  local tops, bottoms = false, false
  for _, w in ipairs(water) do if w[2] < 100 then tops = true end if w[4] > 650 then bottoms = true end end
  check(tops and bottoms, st .. ": the river from edge to edge")
  local br
  for _, e in ipairs(player.deco) do if e.qmMapMember == "ex14:valley:" .. st .. ":b" then br = e end end
  check(br and br.x == 2000 and br.y == 360 and math.abs(math.deg(br.rotation) + 90) < 1e-6, st .. ": the bridge piece on the crossing, along the road")
  local kept_tree = false
  for _, t in ipairs(player.forest) do if t.x == 2010 then kept_tree = true end end
  check(not kept_tree, st .. ": the old tree in the river cleared")
end
do
QM.Data.apply("ex14b", { map_types = { bare = { length = 4000, groups = { stream = { span = "across", river = true, count = 1, area = { from = 2000, to = 2000 } } } } } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex14b:bare"], 5)
local laid, wet = 0, 0
for _, e in ipairs(player.deco) do if e.name == "river" and e.x == 2000 then laid = laid + 1 end end
for _, gt in ipairs(player.groundType) do if gt.name == "water" then wet = wet + 1 end end
check(laid > 0 and wet > 0, "a river with no members: the game's river: " .. laid .. " " .. wet)
end
local ford = { length = 4000, groups = {
  stream = { span = "across", river = true, count = 1, area = { from = 2000, to = 2000 }, ford_chance = 100, bridge = "b",
    members = { { id = "b", as = "decal", image = "dirt2" } } },
  road = { span = "along", road = true, area = { top = 360, bottom = 360 } } } }
QM.Data.apply("ex15", { map_types = { ford = ford } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex15:ford"], 5)
local fords, bridges = 0, 0
for _, c in ipairs(player.qmCrossings or {}) do if c.shape == "ford" then fords = fords + 1 end if c.shape == "bridge" then bridges = bridges + 1 end end
local planks = 0
for _, gt in ipairs(player.groundType) do if gt.name == "wood" and gt.qmMapGroup == "ex15:ford:stream" then planks = planks + 1 end end
check(fords == 1 and bridges == 0 and planks == 0, "ford_chance 100: a ford, no bridge")
local bm = G.box_minus({ 0, 0, 100, 100 }, { 40, 40, 60, 60 })
check(#bm == 4, "a box less one inside it: four left")

-- States: put down as a blast left them (the game's destruction on each alone, quiet, no
-- flying debris), or burnt; rubble round the destroyed ones.
local blasts = {}
function stepScale() return 1 end
function destruction(x, y, radius)
  blasts[#blasts + 1] = { x, y, radius, stepScale() }
  for i = #player.placeables, 1, -1 do
    local o = player.placeables[i]
    if math.abs(o.x - x) < radius and math.abs(o.y - y) < radius then
      table.remove(player.placeables, i)
      table.insert(player.deco, { name = "crate1_destroyed", x = o.x, y = o.y, size = 10 })
      player.particles = player.particles or {}
      table.insert(player.particles, { name = "debris" })
    end
  end
end
local ruined = { length = 4000, groups = {
  crates = { members = { { object = "prop" } }, count = 20, spacing = 120, state = { destroyed = 50, burnt = 100 },
    area = { from = 1000, to = 3000 }, overlap = true },
  rubble = { members = { { as = "decal", image = "dirt2" } }, per_parent = 2, parent_distance = { min = 20, max = 60 }, overlap = true },
  } }
ruined.groups.crates.state.rubble = { group = "rubble" }
QM.Data.apply("ex16", { map_types = { ruined = ruined } })
fresh()
player.endLine = 4000
player.particles = {}
Mt.build(Mt.types["ex16:ruined"], 4)
local standing, wrecks, spots, rubble = 0, 0, 0, 0
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex16:ruined:crates" then standing = standing + 1 end end
for _, e in ipairs(player.deco) do
  if e.name == "crate1_destroyed" then wrecks = wrecks + 1 end
  if e.name == "burnedSpot" then spots = spots + 1 end
  if e.qmMapGroup == "ex16:ruined:rubble" then rubble = rubble + 1 end
end
check(standing + wrecks == 20 and wrecks > 3 and standing > 3, "about half destroyed, as a blast leaves them: " .. wrecks .. " of 20")
check(spots == standing, "the rest burnt, a patch under each: " .. spots)
check(rubble == 2 * wrecks, "two rubble pieces round each destroyed one: " .. rubble)
check(#player.particles == 0, "no flying debris at the start")
local quiet = true
for _, bl in ipairs(blasts) do if bl[4] ~= 0 then quiet = false end end
check(#blasts == 20 - standing and quiet and stepScale() == 1, "one quiet blast for each destroyed one, the sound restored")
-- A member's own state: its destroyed get the group's rubble too.
local ruined2 = { length = 4000, groups = {
  crates = { members = { { object = "prop", state = { destroyed = 100 } } }, count = 5, spacing = 200,
    area = { from = 1000, to = 3000 }, overlap = true, state = { rubble = { group = "bits" } } },
  bits = { members = { { object = "prop" } }, per_parent = 1, parent_distance = { min = 0, max = 5 } } } }
QM.Data.apply("ex18", { map_types = { ruined2 = ruined2 } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex18:ruined2"], 4)
local bits = 0
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex18:ruined2:bits" then bits = bits + 1 end end
check(bits == 5, "a member's own destroyed state, the group's rubble round each, where it stood: " .. bits)
function count_of(list, group, name)
  local n = 0
  for _, e in ipairs(player[list]) do if e.qmMapGroup == group and (name == nil or e.name == name) then n = n + 1 end end
  return n
end
-- A member's own rubble, a child group's member's too, put round its destroyed ones alone.
QM.Data.apply("ex18", { map_types = { ruined3 = { length = 6000, groups = {
  z_crates = { members = { { id = "a", object = "prop", state = { destroyed = 100, rubble = { group = "a_bits", radius = 5 } } }, { id = "b", object = "prop", state = { destroyed = 100 } } },
    count = 12, spacing = 200, area = { from = 1000, to = 5000 }, overlap = true, state = { rubble = { group = "b_bits" } },
    children = { kids = { members = { { object = "prop", state = { destroyed = 100, rubble = { group = "a_kids" } } } }, per_parent = 1, overlap = true } } },
  a_bits = { members = { { rock = 1 } }, per_parent = 1, overlap = true },
  b_bits = { members = { { rock = 2 } }, per_parent = 1, overlap = true },
  a_kids = { members = { { rock = 3 } }, per_parent = 1, overlap = true } } } } })
fresh()
player.endLine = 6000
Mt.build(Mt.types["ex18:ruined3"], 4)
do
local na, nb, nk = count_of("rocks", "ex18:ruined3:a_bits"), count_of("rocks", "ex18:ruined3:b_bits"), count_of("rocks", "ex18:ruined3:a_kids")
check(na > 0 and nb > 0 and na + nb == 12 and nk == 12, "a member's own rubble: " .. na .. ", the group's " .. nb .. ", a child's " .. nk)
  -- What no blast destroys stays (a rock, a ground patch); a house is gone, floor and all; a
  -- concrete bunker goes down to its ruin. Classic's count of buildings brought down stands.
  local crates_only, cover_of = destruction, deleteRelatedCover
  function deleteRelatedCover(id)
    for i = #player.groundType, 1, -1 do if player.groundType[i].cheeseID == id then table.remove(player.groundType, i) end end
  end
  local function build(name, x, y, quality)
    local id = randNbr(9999999)
    table.insert(player.buildings, { name = name, x = x, y = y, rotation = 0, cheeseID = id })
    table.insert(player.groundType, { name = "wood", x = x - 100, y = y - 100, width = 200, length = 200, cover = 50, radius = 0, midpoint = 0, cheeseID = id })
  end
  function createBarn() build("barn", 9000, 300) end
  function createNewBunker2(x, y, quality)
    build("bunker2" .. quality, x, y)
    if quality == "c" then table.insert(player.deployedVehicles, { tag = "zb60", x = x, y = y }) end
  end
  function destruction(x, y, radius)
    for i, b in ipairs(player.buildings) do
      if math.abs(b.x - x) < radius and math.abs(b.y - y) < radius then
        deleteRelatedCover(b.cheeseID)
        if b.name == "bunker2b" then createNewBunker2(b.x, b.y, "c")
        else
          table.insert(player.deco, { name = b.name .. "_destroyed", x = b.x, y = b.y, size = 10 })
          player.mnb2BuildDestroyed = player.mnb2BuildDestroyed + 1
        end
        table.remove(player.buildings, i)
      end
    end
    crates_only(x, y, radius)
  end
  local all = { destroyed = 100 }
  QM.Data.apply("ex18", { map_types = { wrecked = { length = 6000, groups = {
    barns = { members = { { object = "barn" }, { object = "bunker" } }, count = 6, spacing = 300, state = all, rooftops = { chance = 100 } },
    crates = { members = { { object = "prop" } }, count = 5, state = all },
    patches = { members = { { as = "ground", image = "bg2" } }, count = 4, state = all },
    stones = { members = { { rock = 1 } }, count = 7, state = all },
  } } } })
  fresh()
  player.endLine, player.mnb2BuildDestroyed = 6000, 3
  Mt.build(Mt.types["ex18:wrecked"], 4)
  local ruins, floors, wrecks = 0, 0, 0
  for _, e in ipairs(player.deco) do
    if e.name == "barn_destroyed" or e.name == "bunker2c_destroyed" then ruins = ruins + 1 end
    if e.name == "crate1_destroyed" then wrecks = wrecks + 1 end
  end
  for _, g in ipairs(player.groundType) do if g.cover == 50 then floors = floors + 1 end end
  check(#player.buildings == 0 and ruins == 6 and floors == 0, "houses and bunkers left as ruins: " .. #player.buildings .. " standing, " .. ruins .. " ruins, " .. floors .. " floors")
  check(wrecks == 5 and #player.rocks == 7 and count_of("bgPatch", "ex18:wrecked:patches") == 4, "a rock and a patch stay: " .. wrecks .. " " .. #player.rocks .. " " .. count_of("bgPatch", "ex18:wrecked:patches"))
  check(player.mnb2BuildDestroyed == 3 and #player.deployedVehicles == 0, "nothing counted, no gun from a stage")

  -- A fixed placement's state, rubble, buffs and where are a member's.
  QM.Buffs.define("ex18:sign", { time = "lasting", aura = { radius = 50, targets = "all" } })
  QM.Data.apply("ex18", { map_types = { placed = { length = 6000,
    fixed = { { object = "prop", x = 1500, y = 300, state = { destroyed = 100, rubble = { group = "bits" } } }, { object = "prop", x = 2000, y = 300, buffs = { "ex18:sign" } },
      { object = "prop", x = 2500, y = 300, where = { steps = { 100, 200 } } }, { object = "prop", x = 3000, y = 300, where = { steps = { 1, 5 } } },
      { x = 3500, y = 300, group = "filler" }, { rock = 2, x = 4000, y = 300, on_destroyed = { spawn = "later" } } },
    groups = { bits = { members = { { rock = 1 } }, per_parent = 3, overlap = true }, filler = { count = 0, members = { { object = "prop" }, { object = "prop" } } },
      later = { count = 3, members = { { as = "decal", image = "dirt2" } } } } } } })
  fresh()
  player.gameType, player.endLine = 0, 6000
  Mt.build(Mt.types["ex18:placed"], 4)
  local at, holds = {}, 0
  local groups = QM.Buffs.defs["ex18:sign"].held_by and QM.Buffs.defs["ex18:sign"].held_by.groups or {}
  for _, e in ipairs(player.placeables) do
    at[e.x] = true
    if groups[e.qmMapMember] then holds = holds + e.x end
  end
  check(not at[1500] and #player.rocks == 4, "one destroyed, its rubble round it: " .. #player.rocks)
  check(holds == 2000, "its buff on it alone: " .. holds)
  check(not at[2500] and at[3000] and at[3500], "where, at this step or not")
  check(count_of("deco", "ex18:placed:later") == 0, "what a fixed one spawns waits")
  destruction, deleteRelatedCover, createBarn, createNewBunker2 = crates_only, cover_of, nil, nil
end

-- Old shelling: craters last, what stands round them destroyed by chance, the ground scorched.
local shelled = { length = 4000, groups = {
  crates = { members = { { object = "prop" } }, count = 30, spacing = 60, area = { from = 1000, to = 1600 }, overlap = true },
  shells = { count = 3, spacing = 200, area = { from = 1000, to = 1600 }, overlap = true,
    shelling = { radius = 150, destroyed = 100, scorch = 100 } } } }
QM.Data.apply("ex17", { map_types = { shelled = shelled } })
fresh()
player.endLine = 4000
player.particles = {}
blasts = {}
Mt.build(Mt.types["ex17:shelled"], 4)
local holes, scorch, near_standing = {}, 0, 0
for _, e in ipairs(player.deco) do
  if e.qmMapGroup == "ex17:shelled:shells" and e.name == "crater" then holes[#holes + 1] = e end
  if e.qmMapGroup == "ex17:shelled:shells" and e.name == "burnedSpot" then scorch = scorch + 1 end
end
for _, e in ipairs(player.placeables) do
  for _, h in ipairs(holes) do if (e.x - h.x) ^ 2 + (e.y - h.y) ^ 2 < 150 * 150 then near_standing = near_standing + 1 end end
end
local rs = G.report()
check(#holes == 3 and scorch == 3 and rs[#rs].group == "ex17:shelled:shells", "three craters, last, each scorched")
check(near_standing == 0 and #blasts > 0, "nothing left standing within reach: " .. #blasts .. " destroyed")
destruction = nil

-- In battle: what a destroyed member sets off (an explosion, a fire, debris of a group round
-- it, a buff held by its wreck), blasts setting off blasts five deep at most; lamps at night.
local booms = {}
function createExplosion(tag, x, y) booms[#booms + 1] = { tag, x, y } end
function createFire(x, y, size) player.fire[#player.fire + 1] = { x = x, y = y, size = size / 10, burnTime = 10 } end
function destruction(x, y, radius)
  for i = #player.placeables, 1, -1 do
    local o = player.placeables[i]
    if (o.x - x) ^ 2 + (o.y - y) ^ 2 < radius * radius then
      table.remove(player.placeables, i)
      table.insert(player.deco, { name = "crate1_destroyed", x = o.x, y = o.y, size = 10 })
    end
  end
end
function updateLight() ambientLightMax = 0 for _, f in ipairs(player.fire) do ambientLightMax = ambientLightMax + f.size * 50 end end
QM.Buffs.define("ex19:smoky", { name = "Smoky", time = "lasting", move_bonus = -10 })
local fuel = { length = 4000, groups = {
  dump = { members = { { object = "prop", on_destroyed = { explosion = "fuelBlast", fire = 6, spawn = "junk", buff = "ex19:smoky" } } },
    count = 1, area = { from = 2000, to = 2002, top = 300, bottom = 302 } },
  junk = { members = { { as = "decal", image = "dirt2" } }, per_parent = 3 },
  lamps = { members = { { object = "prop", light = { size = 8 } } }, count = 2, spacing = 300, area = { from = 3000, to = 3600 } } } }
QM.Data.apply("ex19", { map_types = { fuel = fuel } })
fresh()
player.endLine = 4000
player.fire = {}
G.wrapped = nil
Mt.build(Mt.types["ex19:fuel"], 4)
local dump
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex19:fuel:dump" then dump = e end end
check(dump and dump.qmOnDestroyed and dump.qmOnDestroyed.spawn == "ex19:fuel:junk", "a member carries what it sets off")
QM.Data.apply("ex20", { map_types = { post = { length = 3000, groups = { posts = { count = 2, spacing = 300,
  members = { { object = "prop", garrison = { units = { "rifleman" }, orders = "hold" }, zone = { radius = 200 } } } } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex20:post"], 2)
local held = Mt.with("garrison")
check(#held == 2 and held[1].value.orders == "hold" and held[1].list == "placeables" and #Mt.with("zone") == 2 and #Mt.with("objective") == 0,
  "keys for what isn't built yet, kept on the pieces and listed")
fresh()
player.endLine = 4000
player.fire = {}
Mt.build(Mt.types["ex19:fuel"], 4)
for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex19:fuel:dump" then dump = e end end
local early = 0
for _, e in ipairs(player.deco) do if e.qmMapGroup == "ex19:fuel:junk" then early = early + 1 end end
check(early == 0, "a group it spawns is put down only then")
destruction(dump.x, dump.y, 20)
local junk, wreck = 0, nil
for _, e in ipairs(player.deco) do
  if e.qmMapGroup == "ex19:fuel:junk" then junk = junk + 1 end
  if e.name == "crate1_destroyed" and e.x == dump.x then wreck = e end
end
check(#booms == 1 and booms[1][1] == "fuelBlast" and booms[1][2] == dump.x, "its explosion at its spot")
check(#player.fire == 1 and math.abs(player.fire[1].size - 0.6) < 1e-9, "its fire")
check(junk == 3, "three pieces of junk round it: " .. junk)
check(wreck and wreck.qmMapGroup == "ex19:fuel:dump:wrecks" and QM.Buffs.defs["ex19:smoky"].held_by.groups["ex19:fuel:dump:wrecks"],
  "its wreck holds its buff")
destruction(dump.x, dump.y, 20)
check(#booms == 1, "set off once")
-- A child group's member too spawns by the group's name.
QM.Data.apply("ex19", { map_types = { nested = { length = 4000, groups = {
  yard = { members = { { rock = 1 } }, count = 1, children = { cans = { members = { { object = "prop", on_destroyed = { spawn = "junk" } } }, on_parent = true, overlap = true } } },
  junk = { members = { { as = "decal", image = "dirt2" } }, per_parent = 3 } } } } })
fresh()
player.endLine, player.fire = 4000, {}
Mt.build(Mt.types["ex19:nested"], 4)
destruction(player.placeables[1].x, player.placeables[1].y, 20)
check(count_of("deco", "ex19:nested:junk") == 3, "what a child group's member spawns: " .. count_of("deco", "ex19:nested:junk"))
fresh()
player.endLine, player.fire = 4000, {}
Mt.build(Mt.types["ex19:fuel"], 4)
-- A blast that sets off another, and that one another...: five deep.
local chain = {}
for i = 1, 8 do chain[i] = { name = "crate1", x = 100 * i, y = 600, qmOnDestroyed = {}, qmMapGroup = "ex19:fuel:dump" } end
for i = 1, 8 do table.insert(player.placeables, chain[i]) end
local deep = 0
createExplosion = function(tag, x, y) deep = deep + 1 destruction(x + 100, y, 20) end
for i = 1, 8 do chain[i].qmOnDestroyed.explosion = "chain" end
destruction(100, 600, 20)
check(deep == 5, "a chain of blasts stops five deep: " .. deep)
-- Lamps: counted as fires while the night's light is summed, gone after.
player.fire = {}
updateLight()
check(ambientLightMax == 2 * 0.8 * 50 and #player.fire == 0, "two lamps light the night, no fire left: " .. ambientLightMax)
-- Fire that spreads: an object near a fire catches, its fire sized from it; at most twenty
-- burn at once; when its fire is out it has burnt down (destroyed as a blast leaves it).
local Bf = QM.Buffs
fresh()
player.fire = { { x = 1000, y = 300, size = 2, burnTime = 10 } }
local stacks = {}
for i = 1, 25 do
  stacks[i] = { name = "crate1", x = 1000 + i * 4, y = 300, qmBurns = 100, qmBox = { 1000, 280, 1100, 320 } }
  table.insert(player.placeables, stacks[i])
end
Bf.with_numbers = stacks
Bf.catch_fire(player)
check(#player.fire == 21 and math.abs(player.fire[2].size - 0.4) < 1e-9, "twenty catch, fires as big as they are: " .. #player.fire)
local first = stacks[1]
for i = #player.fire, 1, -1 do if player.fire[i] == first.qmFire then table.remove(player.fire, i) end end
Bf.catch_fire(player)
local still = false
for _, e in ipairs(player.placeables) do if e == first then still = true end end
check(not still and first.qmFire == nil, "its fire out: burnt down")
Bf.with_numbers = nil
destruction = nil
createExplosion = nil
createFire = nil
updateLight = nil

-- Layers: a ground patch, a canopy over the soldiers (no reach, no shadow, nothing left when
-- destroyed), a game image laid flat.
love.image = { newImageData = function() return {} end }
local tint = { 1, 1, 1, 1 }
love.graphics.getColor = function() return tint[1], tint[2], tint[3], tint[4] end
canopy = img(200, 120)
QM.Data.apply("ex21", { map_types = { layered = { length = 3000, groups = {
  mud = { members = { { image = "bg3", layer = "ground" } }, count = 2, spacing = 300, scale = 2 },
  awnings = { members = { { image = "canopy", layer = "over" } }, count = 2, spacing = 300 },
  crates_flat = { members = { { object = "prop", layer = "flat", image = "crate1" } }, count = 1 } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex21:layered"], 2)
local patches, crowns = 0, {}
for _, e in ipairs(player.bgPatch) do if e.qmMapGroup == "ex21:layered:mud" and e.name == "bg3" and e.scale == 2 then patches = patches + 1 end end
for _, e in ipairs(player.forest) do if e.qmMapGroup == "ex21:layered:awnings" then crowns[#crowns + 1] = e end end
check(patches == 2, "ground patches, at their scale")
check(#crowns == 2 and crowns[1].radius == 0 and crowns[1].qmArt == "canopy" and crowns[1].qmDestroyed == "qmmap:blank",
  "a canopy over the soldiers: hides no one, leaves nothing")
tint = { 0, 0, 0, 50 / 255 }
local shade = QM.Map.tree(crowns[1])
tint = { 1, 1, 1, 1 }
check(shade ~= canopy and QM.Map.tree(crowns[1]) == canopy, "no shadow, drawn over the soldiers")
-- Blown up: the game's destroyed tree is drawn as what the piece leaves, on a loaded save too.
do
local function game_destruction(x, y)
  for i = #player.forest, 1, -1 do
    local e = player.forest[i]
    if e.x == x and e.y == y then
      table.remove(player.forest, i)
      table.insert(player.deco, { name = "tree_destroyed", x = x, y = y, size = 10 })
    end
  end
end
local function blown(crown)
  destruction(crown.x, crown.y, 50)
  local d = player.deco[#player.deco]
  return d.name == "tree_destroyed" and d.x == crown.x and d.qmArt
end
destruction, QM.Map.wrapped = game_destruction, nil
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex21:layered"], 2)
crowns = {}
for _, e in ipairs(player.forest) do if e.qmMapGroup == "ex21:layered:awnings" then crowns[#crowns + 1] = e end end
check(blown(crowns[1]) == "qmmap:blank", "a destroyed canopy leaves nothing")
destruction, QM.Map.wrapped = game_destruction, nil
QM.Events.emit("game_loaded")
check(blown(crowns[2]) == "qmmap:blank", "nor on a loaded save")
destruction, QM.Map.wrapped = nil, nil
end
local flat = 0
for _, e in ipairs(player.deco) do if e.qmMapGroup == "ex21:layered:crates_flat" then flat = flat + 1 end end
check(flat == 1, "an object's image laid flat as a decal")

-- Looks: by snow and by the sides' factions, weighted; none holding, the member's own.
QM.Data.apply("ex22", { map_types = { looks = { length = 3000, groups = { pines = { count = 30, spacing = 60,
  members = { { as = "decal", image = "dirt1", looks = {
    { image = "dirt2", snow = true },
    { image = "dirt3", factions = { "example_army" }, weight = 3 },
    { image = "crate1", factions = { "example_army" }, weight = 1 } } } } } } } } })
local function looks_now(snowy, fac)
  fresh()
  player.endLine = 3000
  player.snowDay = snowy and 1 or 0
  player.qmFaction = fac
  Mt.build(Mt.types["ex22:looks"], 6)
  local n = {}
  for _, e in ipairs(player.deco) do if e.qmMapGroup == "ex22:looks:pines" then n[e.name] = (n[e.name] or 0) + 1 end end
  return n
end
local plain = looks_now(false, {})
check(plain.dirt1 == 30, "no look holds: its own")
local snowy = looks_now(true, {})
check(snowy.dirt2 == 30, "snow: the snow look")
local army = looks_now(false, { axis = "example_army" })
check((army.dirt3 or 0) + (army.crate1 or 0) == 30 and (army.dirt3 or 0) > (army.crate1 or 0) and (army.crate1 or 0) > 0,
  "an army's looks, by weight: " .. tostring(army.dirt3) .. " " .. tostring(army.crate1))
-- The map type's own snow, or the battle's over it.
do
local function snow_looks(own, battle)
  Mt.types["ex22:looks"].snow = own
  fresh()
  player.endLine = 3000
  player.snowDay = 0
  Mt.build(Mt.types["ex22:looks"], 6, battle)
  local n = 0
  for _, e in ipairs(player.deco) do if e.name == "dirt2" then n = n + 1 end end
  return n
end
check(snow_looks(true) == 30 and snow_looks("patchy") == 30, "a type with snow: the snow look")
check(snow_looks(false) == 0 and snow_looks(false, true) == 30 and snow_looks(true, false) == 0, "the battle's snow over the type's")
Mt.types["ex22:looks"].snow = nil
end
player.snowDay, player.qmFaction = nil, nil

-- Hills: high ground on top, slopes that slow those walking up from either side.
QM.Data.apply("ex23", { map_types = { hills = { length = 3000, groups = { knolls = { count = 1, area = { from = 1500, to = 1502, top = 359, bottom = 361 },
  hill = { radius = 150, crest = 50 } } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex23:hills"], 2)
local hill_areas = Mt.areas("hill")
local slopes = {}
for _, gt in ipairs(player.groundType) do if gt.qmMapGroup == "ex23:hills:knolls" then slopes[#slopes + 1] = gt end end
table.sort(slopes, function(a, c) return a.x < c.x end)
check(#hill_areas == 1 and hill_areas[1].r == 150 and hill_areas[1].effects[1] == "qm:high_ground", "a hill: high ground round it")
check(QM.Buffs.defs["qm:high_ground"] ~= nil, "high ground: a buff like the game's")
check(#slopes == 2 and slopes[1].incline == 1 and slopes[2].incline == -1 and slopes[1].width == 100 and slopes[2].x == hill_areas[1].x + 50,
  "its slopes: uphill from the west and from the east, crest between")
local patch = 0
for _, e in ipairs(player.bgPatch) do if e.qmMapGroup == "ex23:hills:knolls" then patch = patch + 1 end end
check(patch == 1, "its ground: a patch of the game's")

-- Cover the AI finds: a group's fences lay the game's cover entries, and a mod image as an object
-- lays cover only when given.
QM.Data.apply("ex24", { map_types = { cover = { length = 3000, groups = {
  fences = { members = { { object = "fence1" } }, count = 3, spacing = 300 },
  crates = { members = { { object = "prop", image = "crate1", cover = 60 } }, count = 2, spacing = 300 },
  bare = { members = { { object = "prop", image = "crate1" } }, count = 2, spacing = 300 } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex24:cover"], 2)
local by_id = {}
for _, l in ipairs({ "placeables" }) do
  for _, e in ipairs(player[l]) do if e.qmMapGroup then by_id[e.cheeseID or e] = e.qmMapGroup end end
end
local covers = { fences = 0, crates = 0, bare = 0 }
for _, gt in ipairs(player.groundType) do
  local g = gt.cheeseID and by_id[gt.cheeseID]
  if g and (tonumber(gt.cover) or 0) > 0 then
    local k = g:match("([^:]+)$")
    covers[k] = covers[k] + 1
    if k == "crates" then check(gt.cover == 60, "the cover given: " .. gt.cover) end
  end
end
check(covers.fences >= 6 and covers.crates >= 2 and covers.bare == 0, "cover the AI finds: fences " .. covers.fences .. ", crates " .. covers.crates .. ", bare " .. covers.bare)

-- Sight on a grid: the same answers as the game's walks over every tree and rock, at 5000
-- spots over a map of 1500 trees (type 8's trunks a quarter of their radius) and 300 rocks.
fresh()
local rs = G.random(77)
for i = 1, 1500 do
  table.insert(player.forest, { type = 1 + math.floor(rs.float() * 10), x = rs.float() * 8000, y = rs.float() * 720, radius = 10 + rs.float() * 60 })
end
for i = 1, 300 do table.insert(player.rocks, { x = rs.float() * 8000, y = rs.float() * 720, size = 2 + rs.float() * 8 }) end
local function game_trees(losx, losy)
  for ii = 1, #player.forest do
    local t = player.forest[ii]
    local trunk = t.type == 8 and t.radius / 4 or t.radius
    local ax, ay = math.abs(losx - t.x), math.abs(losy - t.y)
    if math.sqrt(ax * ax + ay * ay) < trunk then return true end
  end
  return false
end
local function game_rocks(losx, losy)
  for ii = 1, #player.rocks do
    local o = player.rocks[ii]
    local ax, ay = math.abs(losx - o.x), math.abs(losy - o.y)
    if math.sqrt(ax * ax + ay * ay) < (50 * o.size) / 10 then return true end
  end
  return false
end
local same, blocked = true, 0
local t0 = os.clock()
for i = 1, 5000 do
  local x, y = rs.float() * 8000, rs.float() * 720
  local a, c = __qm_los_trees(x, y), __qm_los_rocks(x, y)
  if a ~= game_trees(x, y) or c ~= game_rocks(x, y) then same = false end
  if a or c then blocked = blocked + 1 end
end
check(same and blocked > 500, "sight on a grid: the game's answers at every spot (" .. blocked .. " of 5000 blocked)")
table.remove(player.forest, 1)
local gone = player.forest[1]
local gx, gy = gone.x, gone.y
table.remove(player.forest, 1)
check(__qm_los_trees(gx, gy) == game_trees(gx, gy), "a tree gone: the grid built again")
-- Ridges: a crest blocks sight across it, unless whoever looks or is looked at is on the hill.
fresh()
player.qmRidges = { { x = 2000, y = 360, r = 200, crest = 40 } }
__qm_los_begin(1500, 360, 2500, 360)
check(__qm_los_trees(2005, 360) == true and __qm_los_trees(2100, 360) == false, "the crest blocks sight across it, its slope not")
check(__qm_los_trees(2035, 360) == true and __qm_los_trees(2045, 360) == false, "over its whole flat top")
__qm_los_begin(1950, 360, 2500, 360)
check(__qm_los_trees(2005, 360) == false, "one on the hill sees over it")
__qm_los_begin(1500, 360, 2080, 360)
check(__qm_los_trees(2005, 360) == false, "one on the hill is seen")
player.qmRidges = nil

-- Ground terrains: a picture tiled over a size, its edges faded.
local function pixels(w, h, a)
  local d = { w = w, h = h, px = {} }
  for i = 0, w * h - 1 do d.px[i] = { 1, 1, 1, a or 1 } end
  function d:getWidth() return self.w end
  function d:getHeight() return self.h end
  function d:paste(src, dx, dy, sx, sy, sw, sh)
    for y = 0, sh - 1 do for x = 0, sw - 1 do
      local s = src.px[(sy + y) * src.w + sx + x]
      self.px[(dy + y) * self.w + dx + x] = { s[1], s[2], s[3], s[4] }
    end end
  end
  function d:mapPixel(fn)
    for y = 0, self.h - 1 do for x = 0, self.w - 1 do
      local p = self.px[y * self.w + x]
      p[1], p[2], p[3], p[4] = fn(x, y, p[1], p[2], p[3], p[4])
    end end
  end
  return d
end
local tex = pixels(4, 4)
tex.px[0] = { 0.5, 0.5, 0.5, 1 }
QM.Data.image_data = function() return tex end
love.image.newImageData = function(w, h) return pixels(w, h, 0) end
local made
local old_new = love.graphics.newImage
love.graphics.newImage = function(d) made = d return { getWidth = function() return d.w end, getHeight = function() return d.h end } end
G.ground_image("x.png", { width = 10, height = 8 }, 2)
check(made.w == 10 and made.h == 8 and made.px[4 * 10 + 4][1] == 0.5 and made.px[8 + 4 * 10][1] == 0.5, "tiled: the texture again every 4")
check(made.px[0][4] == 0 and made.px[1 * 10 + 1][4] == 0.5 and made.px[4 * 10 + 4][4] == 1, "its edges faded over 2")
G.ground_image("x.png", { width = 9, height = 9 }, "round")
check(made.px[4 * 9 + 4][4] == 1 and made.px[0][4] == 0 and made.px[4 * 9][4] == 0, "round: whole in the middle, gone at the corners and edges")
love.graphics.newImage = old_new
-- Snow: the game's ground patches go under it, a mod's own pictures stay.
fresh()
player.bgPatch = { { name = "bg2", x = 1, y = 1 }, { name = "bg1", x = 2, y = 2, qmArt = "qmmap:ex:mud" } }
Mt.snow(player, true)
check(#player.bgPatch == 1 and player.bgPatch[1].qmArt == "qmmap:ex:mud", "snow: a mod's ground pictures stay")

-- Why the rest found no room: too near each other; a rule nothing meets.
QM.Data.apply("ex25", { map_types = { why = { length = 3000, groups = {
  crowded = { members = { { object = "prop" } }, count = 10, spacing = 200, area = { from = 1000, to = 1100, top = 300, bottom = 400 } },
  lonely = { members = { { object = "prop" } }, count = 3, near = { { group = "roads", weight = 10, range = 50 } } } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex25:why"], 2)
local whys = {}
for _, x in ipairs(G.report()) do whys[x.group] = x.why end
check(whys["ex25:why:crowded"] == "spacing" and whys["ex25:why:lonely"] == "rules",
  "why: " .. tostring(whys["ex25:why:crowded"]) .. ", " .. tostring(whys["ex25:why:lonely"]))

-- Fixed placements: each where it is put, before the groups, which keep off it.
QM.Data.apply("ex26", { map_types = { fixed = { length = 3000,
  fixed = { { id = "gate_rock", rock = 3, x = 1500, y = 360 }, { id = "post", x = 2000, y = 200, rotation = 90,
    prefab = { { rock = 1, dx = 0, dy = 0 }, { rock = 2, dx = 100, dy = 0 } } } },
  groups = { stones = { members = { { rock = 4 } }, count = 40, spacing = 20, area = { from = 1400, to = 1600, top = 260, bottom = 460 } } } } } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex26:fixed"], 3)
local gate, post, near_gate = nil, {}, 0
for _, e in ipairs(player.rocks) do
  if e.qmMapMember == "ex26:fixed:fixed:gate_rock" then gate = e end
  if e.qmMapMember == "ex26:fixed:fixed:post" then post[#post + 1] = e end
end
for _, e in ipairs(player.rocks) do
  if e.qmMapGroup == "ex26:fixed:stones" and math.abs(e.x - 1500) < 15 and math.abs(e.y - 360) < 15 then near_gate = near_gate + 1 end
end
table.sort(post, function(a, c) return a.y < c.y end)
check(gate and gate.x == 1500 and gate.y == 360, "a fixed rock where it is put")
check(#post == 2 and math.abs(post[2].x - 2000) < 1e-6 and math.abs(post[2].y - 300) < 1e-6, "a fixed prefab, turned as one")
check(near_gate == 0, "the groups keep off it")
-- With no groups: its images are loaded all the same.
do
local data_image, sign = QM.Data.image, img(40, 40)
QM.Data.image = function(file) return file == "C:/m/sign.png" and sign or nil end
QM.Data.apply("ex26b", { map_types = { signs = { length = 3000, fixed = { { image_file = "C:/m/sign.png", image_key = "m:sign.png", as = "decal", x = 1500, y = 360 } } } } })
QM.Data.image = data_image
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex26b:signs"], 3)
local signed
for _, e in ipairs(player.deco) do if e.x == 1500 and e.y == 360 then signed = e.qmArt end end
check(signed == "qmmap:m:sign.png", "a fixed picture on a type with no groups: " .. tostring(signed))
end

do
-- Rules per parent: bushes forced onto oaks, a ring round each pine.
QM.Data.apply("ex27", { map_types = { byp = { length = 4000, groups = { trees = {
  members = { { id = "oak", tree = 2 }, { id = "pine", tree = 9 } }, count = 6, spacing = 300, area = { from = 1000, to = 3500, top = 200, bottom = 520 },
  children = { bushes = { members = { { id = "b", as = "decal", image = "dirt1" } }, overlap = true,
    by_parent = { oak = { on_parent = true, per_parent = 1 }, pine = { pattern = "ring", pattern_count = 4, pattern_radius = 80 } } } } } } } } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex27:byp"], 6)
local oaks_ok, rings_ok, n_oak, n_pine = true, true, 0, 0
for _, t in ipairs(player.forest) do
  if t.qmMapGroup == "ex27:byp:trees" then
    local near = {}
    for _, d in ipairs(player.deco) do
      if d.qmMapGroup == "ex27:byp:trees:bushes" and (d.x - t.x) ^ 2 + (d.y - t.y) ^ 2 < 90 * 90 then near[#near + 1] = d end
    end
    if t.qmMapMember == "ex27:byp:trees:oak" then
      n_oak = n_oak + 1
      if not (#near == 1 and near[1].x == t.x and near[1].y == t.y) then oaks_ok = false end
    else
      n_pine = n_pine + 1
      if #near ~= 4 then rings_ok = false end
      for _, d in ipairs(near) do if math.abs(math.sqrt((d.x - t.x) ^ 2 + (d.y - t.y) ^ 2) - 80) > 0.01 then rings_ok = false end end
    end
  end
end
check(n_oak > 0 and n_pine > 0 and oaks_ok and rings_ok, "by_parent: a bush on each oak, a ring of four round each pine: " .. n_oak .. " " .. n_pine)
-- Shapes: an ellipse, a band along a road; patterns: a grid, rows; a line along a shape's edge.
QM.Data.apply("ex28", { map_types = { shp = { length = 4000, groups = {
  road = { span = "along", road = true, area = { top = 360, bottom = 360 } },
  pond = { members = { { as = "decal", image = "dirt1" } }, count = 40, spacing = 20, overlap = true, shape = { kind = "ellipse", x = 1500, y = 200, rx = 200, ry = 80 } },
  verge = { members = { { as = "decal", image = "dirt2" } }, count = 20, spacing = 40, overlap = true, shape = { kind = "band", group = "road", width = 200 } },
  orchard = { members = { { as = "decal", image = "dirt3" } }, overlap = true, area = { from = 2500, to = 2900, top = 500, bottom = 700 }, pattern = { kind = "grid", spacing = { 100, 100 } } },
  vines = { members = { { as = "decal", image = "dirt1" } }, overlap = true, area = { from = 3200, to = 3600, top = 500, bottom = 700 }, pattern = { kind = "staggered", spacing = { 100, 50 } } },
  hedge = { line = { shape = { kind = "rect", x0 = 600, y0 = 500, x1 = 900, y1 = 650 } }, members = { { as = "decal", image = "fencePost" } }, overlap = true } } } } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex28:shp"], 3)
local by = {}
for _, d in ipairs(player.deco) do
  local g = type(d.qmMapGroup) == "string" and d.qmMapGroup:match("^ex28:shp:(%a+)$")
  if g then by[g] = by[g] or {} table.insert(by[g], d) end
end
local in_pond, in_band = true, true
for _, d in ipairs(by.pond or {}) do if ((d.x - 1500) / 200) ^ 2 + ((d.y - 200) / 80) ^ 2 > 1 then in_pond = false end end
for _, d in ipairs(by.verge or {}) do if math.abs(d.y - 360) > 100 then in_band = false end end
check(#(by.pond or {}) > 10 and in_pond, "shape ellipse: all inside it: " .. #(by.pond or {}))
check(#(by.verge or {}) > 5 and in_band, "shape band: all within the road's band")
local cols, rows = {}, {}
for _, d in ipairs(by.orchard or {}) do cols[d.x] = true rows[d.y] = true end
local nc, nr = 0, 0
for _ in pairs(cols) do nc = nc + 1 end
for _ in pairs(rows) do nr = nr + 1 end
check(#(by.orchard or {}) == nc * nr and nc >= 3 and nr >= 2, "grid: rows by columns: " .. nc .. " x " .. nr)
local stag = {}
for _, d in ipairs(by.vines or {}) do stag[d.y] = stag[d.y] or {} table.insert(stag[d.y], d.x) end
local offs = {}
for y, xs in pairs(stag) do table.sort(xs) offs[#offs + 1] = xs[1] % 100 end
local shifted = false
for i = 2, #offs do if math.abs(offs[i] - offs[1]) > 1 then shifted = true end end
check(#offs >= 3 and shifted, "staggered: every other row moved half a step")
local on_edge = true
for _, d in ipairs(by.hedge or {}) do
  local edge = math.abs(d.x - 600) < 1 or math.abs(d.x - 900) < 1 or math.abs(d.y - 500) < 1 or math.abs(d.y - 650) < 1
  if not edge then on_edge = false end
end
check(#(by.hedge or {}) > 8 and on_edge, "a line along a shape's edge: " .. #(by.hedge or {}))
-- A painted mask: none where it is black.
QM_MASKS = { ["m.png"] = { w = 2, h = 1, data = string.char(0, 255) } }
QM.Data.apply("ex29", { map_types = { msk = { length = 4000, groups = { half = { members = { { as = "decal", image = "dirt1" } },
  count = 30, spacing = 30, overlap = true, area = { from = 1000, to = 3000 }, mask_file = "m.png" } } } } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex29:msk"], 3)
local left_half = 0
local total_m = 0
for _, d in ipairs(player.deco) do if d.qmMapGroup == "ex29:msk:half" then total_m = total_m + 1 if d.x < 2000 then left_half = left_half + 1 end end end
check(total_m == 30 and left_half == 0, "a mask: none where it is black: " .. left_half .. " of " .. total_m)
QM_MASKS = nil
end

-- A building a group puts down over another group's pieces: refused, the pieces kept (the
-- game's builder clears what is on its floors; not what a group placed).
do
  function createBarn()
    table.insert(player.buildings, { name = "barn", x = 100, y = 100, cheeseID = 77 })
    table.insert(player.groundType, { name = "dirt", x = 0, y = 0, width = 300, length = 200, cover = 50, radius = 0, cheeseID = 77 })
  end
  QM.Data.apply("ex30", { map_types = { farm = { length = 3000, groups = {
    a_crates = { members = { { object = "prop" } }, count = 25, spacing = 60, area = { from = 1000, to = 1600, top = 200, bottom = 500 } },
    barns = { members = { { prefab = { { object = "barn" }, { rock = 1, dx = 400 } } } }, count = 3, area = { from = 1000, to = 1600, top = 200, bottom = 500 } } } } } })
  fresh()
  player.endLine = 3000
  Mt.build(Mt.types["ex30:farm"], 2)
  local put = 0
  for _, x in ipairs(G.report()) do if x.group == "ex30:farm:a_crates" then put = x.placed end end
  local crates = 0
  for _, e in ipairs(player.placeables) do if e.qmMapGroup == "ex30:farm:a_crates" then crates = crates + 1 end end
  check(put > 10 and crates == put, "the crates kept where barns would not fit: " .. crates .. " of " .. put)
  createBarn = nil
end

-- Prefabs: pieces at their offsets, turned as one; all of it, or none.
local farm = { length = 4000, groups = { yards = { count = 3, spacing = 600, rotation = 90,
  members = { { id = "yard", prefab = { { rock = 1, dx = 0, dy = 0 }, { tree = 3, dx = 100, dy = 0 }, { as = "decal", image = "dirt2", dx = 0, dy = 60 } } } } } } }
QM.Data.apply("ex6", { map_types = { farm = farm } })
fresh()
player.endLine = 4000
Mt.build(Mt.types["ex6:farm"], 8)
local yard_rocks, ok_off = {}, true
for _, e in ipairs(player.rocks) do if e.qmMapMember == "ex6:farm:yards:yard" then yard_rocks[#yard_rocks + 1] = e end end
check(#yard_rocks == 3, "three yards: " .. #yard_rocks)
for _, rk in ipairs(yard_rocks) do
  -- Turned 90 degrees: the tree 100 across becomes 100 down; the decal 60 down becomes 60 to the left.
  local tree, decal = false, false
  for _, e in ipairs(player.forest) do
    if e.qmMapMember == "ex6:farm:yards:yard" and math.abs(e.x - rk.x) < 0.01 and math.abs(e.y - (rk.y + 100)) < 0.01 then tree = true end
  end
  for _, e in ipairs(player.deco) do
    if e.qmMapMember == "ex6:farm:yards:yard" and math.abs(e.x - (rk.x - 60)) < 0.01 and math.abs(e.y - rk.y) < 0.01 then decal = true end
  end
  ok_off = ok_off and tree and decal
end
check(ok_off, "each yard's tree and decal at their turned offsets")
-- A yard that can't fit leaves none of its pieces.
local tight = { length = 3000, groups = { yards = { count = 1, area = { top = 600, bottom = 700 }, rotation = 0,
  members = { { prefab = { { rock = 1, dx = 0, dy = 0 }, { rock = 2, dx = 0, dy = 300 } } } } } } }
QM.Data.apply("ex7", { map_types = { tight = tight } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex7:tight"], 8)
check(#player.rocks == 0 and G.report()[1].short == 1, "the second piece off the map: none of it")

-- A count larger than the map allows: reported, not hung.
local packed = { length = 3000, groups = { many = { members = { { tree = 1 } }, count = 5000, spacing = 100 } } }
QM.Data.apply("ex2", { map_types = { packed = packed } })
fresh()
player.endLine = 3000
Mt.build(Mt.types["ex2:packed"], 5)
local rep = G.report()[1]
check(rep.wanted == 5000 and rep.placed < 400 and rep.short == 5000 - rep.placed, "short, reported: " .. rep.placed)

-- Order: priority first; a group a near-rule names comes before the one naming it.
local order = G.order({ id = "o:t", groups = { a = { priority = 90, near = { { group = "c" } } }, b = { priority = 70 }, c = { priority = 10 } } })
local names = {}
for _, g in ipairs(order) do names[#names + 1] = g.name end
check(table.concat(names, ",") == "c,a,b", "order: " .. table.concat(names, ","))
done()
"##,
    );
}

/// Map groups' chance and vacant places, hand placements (a slot a group fills, chance, spread,
/// links beside another's piece), rooftops on a group's buildings, and a map taller than 720:
/// its size, density and the game's own scatter over every band.
#[test]
fn map_groups_chance_hand_placement_and_height() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "buffs_runtime.lua",
            "map_runtime.lua",
            "maps_runtime.lua",
            "mapgroups_runtime.lua",
        ],
        r##"
local state = 1
love = { math = {
    random = function(a, b)
      state = (state * 48271) % 2147483647
      if a == nil then return state / 2147483647 end
      if b == nil then a, b = 1, a end
      return a + state % (b - a + 1)
    end,
    setRandomSeed = function(s) state = (s % 2146483646) + 1 end,
    getRandomState = function() return tostring(state) end,
    setRandomState = function(s) state = tonumber(s) end },
  graphics = { newImage = function(path) return { file = path, getWidth = function() return 100 end, getHeight = function() return 60 end } end } }
function randNbr(n) return love.math.random(1, n) end
local function img(w, h) return { getWidth = function() return w end, getHeight = function() return h end } end
crate1 = img(60, 60)
bg = img(10, 10)
function mapSanity() return true end
function roadClear() end
function deleteRelatedCover() end
function buffer() end
function buffUpdate() end
-- The game's trees: each band's y within 0 to 720, as the game lays them.
function createTree(n)
  for _ = 1, n do player.forest[#player.forest + 1] = { name = "tree1", x = 700 + randNbr(4000), y = randNbr(720), size = 10 } end
end
function createGermanBuilding(x, y)
  local id = randNbr(9999999)
  player.buildings[#player.buildings + 1] = { name = "germanBuilding", x = x, y = y, rotation = 0, cheeseID = id }
  player.groundType[#player.groundType + 1] = { name = "concrete", x = x, y = y, width = 320, length = 490, cover = 75, cheeseID = id, radius = 0, midpoint = 0 }
end
function createSandBagWall2(x, y)
  local id = randNbr(9999999)
  player.placeables[#player.placeables + 1] = { name = "sandBags", x = x, y = y, size = 14, rotation = 0, cheeseID = id }
end
local function fresh(length)
  player = { gameType = 1, gainz = 1, endLine = length or 6000, groundType = {}, deco = {}, placeables = {}, buildings = {},
    forest = {}, rocks = {}, leaves = {}, bgPatch = {}, road = {}, lootables = {}, deployedTroops = {},
    deployedVehicles = {}, skill = {}, bc = {} }
end
fresh()
--RUNTIMES--
local Mt, G = QM.Maps, QM.Maps.Groups
local function build(key, seed, t)
  QM.Data.apply("hp", { map_types = { [key] = t } })
  fresh(t.length)
  Mt.build(Mt.types["hp:" .. key], seed)
  local by = {}
  for _, r in ipairs(G.report()) do by[r.group:match("[^:]+$")] = r end
  return by
end

-- chance: never on the map at 0, always at 100 (unset), on some seeds at 50.
local seen = 0
for seed = 1, 40 do
  local by = build("maybe", seed, { length = 4000, groups = { rocks = { members = { { rock = 1 } }, count = 5, chance = 50 } } })
  if by.rocks.skipped ~= "chance" then seen = seen + 1 end
end
check(seen > 8 and seen < 32, "chance 50: on " .. seen .. " maps of 40")
local by = build("never", 3, { length = 4000, groups = { rocks = { members = { { rock = 1 } }, count = 5, chance = 0 } } })
check(by.rocks.skipped == "chance" and #player.rocks == 0, "chance 0: never")
-- A group's chance draws dice of its own: the other groups land where they did.
local function rocks_at(t)
  build("dice", 9, t)
  local out = {}
  for _, r in ipairs(player.rocks) do out[#out + 1] = math.floor(r.x) .. "," .. math.floor(r.y) end
  return table.concat(out, ";")
end
local base = rocks_at({ length = 4000, groups = { a = { members = { { rock = 2 } }, count = 6 }, b = { members = { { tree = 1 } }, count = 4 } } })
local with = rocks_at({ length = 4000, groups = { a = { members = { { rock = 2 } }, count = 6 }, b = { members = { { tree = 1 } }, count = 4, chance = 50 } } })
check(base == with, "another group's chance moves no piece of this one")

-- vacant: places left empty count toward the count, not as no room.
by = build("gaps", 5, { length = 6000, groups = { rocks = { members = { { rock = 1 } }, count = 40, spacing = 80, vacant = 50 } } })
check(by.rocks.vacant and by.rocks.vacant > 5 and by.rocks.placed + by.rocks.vacant == 40 and (by.rocks.short or 0) == 0,
  "vacant 50: " .. by.rocks.placed .. " down, " .. tostring(by.rocks.vacant) .. " empty")
by = build("none", 5, { length = 6000, groups = { rocks = { members = { { rock = 1 } }, count = 10, vacant = 100 } } })
check(by.rocks.placed == 0 and (by.rocks.short or 0) == 0, "vacant 100: every place empty, none short")

-- Hand placements: a slot a group fills (count = 0: put down only there), by its weights.
local slots = { length = 5000,
  groups = { stones = { count = 0, members = { { id = "small", rock = 1 }, { id = "big", rock = 4 } } } },
  fixed = {
    { group = "stones", x = 2000, y = 300, name = "first" },
    { group = "stones", x = 9, y = 9, link = { to = "first", side = "right", gap = 50, pick = "different" } },
    { group = "stones", x = 9, y = 9, link = { to = "first", side = "below", gap = 20, offset = 0, pick = "same" } },
    { rock = 3, x = 3000, y = 300, chance = 0 },
    { rock = 5, x = 3500, y = 300, spread = 60 },
  } }
local picks = {}
for seed = 1, 12 do
  by = build("slots", seed, slots)
  check(by.stones.placed == 0, "the group itself puts none down")
  local boxes = {}
  for _, pc in ipairs(G.pieces()) do
    if pc.fixed then boxes[pc.fixed] = { box = pc.box, member = pc.member } end
  end
  check(boxes[1] and boxes[2] and boxes[3] and not boxes[4] and boxes[5], "seed " .. seed .. ": the slots down, chance 0 not")
  picks[boxes[1].member] = true
  check(math.abs(boxes[2].box[1] - (boxes[1].box[3] + 50)) < 1, "linked right, 50 from its box: " .. boxes[2].box[1] .. " " .. boxes[1].box[3])
  check(math.abs((boxes[3].box[2]) - (boxes[1].box[4] + 20)) < 1, "linked below, 20 from its box")
  check(boxes[2].member ~= boxes[1].member and boxes[3].member == boxes[1].member, "different and the same member")
  local cx = (boxes[5].box[1] + boxes[5].box[3]) / 2
  check(math.abs(cx - 3500) <= 61, "spread within 60")
end
check(picks.small and picks.big, "the slot's member varies by seed")
-- The same seed, the same picks.
build("slots", 4, slots)
local a1 = G.pieces()[1].member
build("slots", 4, slots)
check(G.pieces()[1].member == a1, "the same seed, the same pick")

-- Rooftops on a group's buildings: each with a roof, at its chance.
by = build("roofs", 2, { length = 8000, groups = { houses = { count = 3, spacing = 600, area = { from = 1000 },
  members = { { object = "germanBuilding" } }, rooftops = { chance = 100, object = "sandBags" } } } })
check(#player.buildings == 3 and #Mt.rooftops() == 3, "a rooftop on each building: " .. #player.buildings .. " " .. #Mt.rooftops())

-- A span with a pattern: its lines at regular places, as a grid of blocks has its streets.
cobbleRoad = img(120, 600)
by = build("grid", 3, { length = 6000, groups = { streets = { span = "across", road = "cobble", pattern = { kind = "rows", spacing = 1000 },
  area = { from = 1000, to = 5000 } } } })
local xs = {}
for _, r in ipairs(player.road) do xs[#xs + 1] = math.floor(r.x + 0.5) end
table.sort(xs)
local uniq = {}
for _, x in ipairs(xs) do if uniq[#uniq] ~= x then uniq[#uniq + 1] = x end end
check(by.streets.wanted == 4 and by.streets.placed == 4, "a street every 1000: " .. by.streets.wanted .. " " .. tostring(by.streets.placed))
check(table.concat(uniq, ",") == "1500,2500,3500,4500", "at 1500, 2500, 3500, 4500: " .. table.concat(uniq, ","))

-- Taller: the size, a density that grows with the height, the game's scatter over each band.
by = build("tall", 6, { length = 5000, height = 2160, trees = 90,
  groups = { stones = { members = { { rock = 1 } }, density = 2, spacing = 30 } } })
check(Mt.size().height == 2160, "the map's height from its type")
check(by.stones.wanted == 30, "density for each 1000 long and 720 high: " .. by.stones.wanted)
local low, high = 0, 0
for _, tr in ipairs(player.forest) do
  if tr.y < 720 then low = low + 1 elseif tr.y >= 1440 then high = high + 1 end
end
check(#player.forest == 90 and low > 10 and high > 10, "the game's trees over every band: " .. low .. " " .. high)
build("short", 6, { length = 5000, groups = { stones = { members = { { rock = 1 } }, count = 1 } } })
check(Mt.size().height == 720, "the next map, with none: 720 again")
done()
"##,
    );
}

/// Map types: built from the game's pieces on Classic's field (by weight, with the game's own
/// as a choice) and as a Campaign map; the same seed builds the same map; buildings whose
/// builders choose their own spot are moved, floors and all; rooftops hold the high ground; the
/// background is held over the game's.
#[test]
fn map_types() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "map_runtime.lua",
            "structures_runtime.lua",
            "campaign_runtime.lua",
            "maps_runtime.lua",
        ],
        r##"
-- The game's dice: love.math's random state, which can be seeded and set back.
local state = 1
love = { math = {
    random = function(a, b)
      state = (state * 48271) % 2147483647
      if a == nil then return state / 2147483647 end
      if b == nil then a, b = 1, a end
      return a + state % (b - a + 1)
    end,
    setRandomSeed = function(s) state = (s % 2147483646) + 1 end,
    getRandomState = function() return tostring(state) end,
    setRandomState = function(s) state = tonumber(s) end },
  graphics = { newImage = function(path) return { file = path } end } }
function randNbr(n) return love.math.random(1, n) end
bg = { file = "sprites/bg.png" }
local made = {}
local function counter(name) return function(n) made[name] = (made[name] or 0) + n end end
createTree, createRock, createHedge, createLeave, createFlower, createPlant, createMud =
  counter("trees"), counter("rocks"), counter("hedges"), counter("leaves"), counter("flowers"), counter("plants"), counter("mud")
cleared = 0
function roadClear(r) cleared = cleared + 1 end
function mapSanity(s) return true end
function deleteRelatedCover(id)
  for i = #player.groundType, 1, -1 do if player.groundType[i].cheeseID == id then table.remove(player.groundType, i) end end
end
-- A house builder that picks its own spot: the building, its floor, a chair on it.
function createSmallHouse()
  local x, y, id = 500 + randNbr(9000), 200 + randNbr(300), randNbr(9999999)
  player.buildings[#player.buildings + 1] = { name = "smallHouse", x = x, y = y, rotation = 0, cheeseID = id }
  player.groundType[#player.groundType + 1] = { name = "wood", x = x - 130, y = y - 90, width = 260, length = 180, cover = 50, cheeseID = id, radius = 0, midpoint = 0 }
  player.deco[#player.deco + 1] = { name = "chair", x = x + 20, y = y, size = 2 }
end
-- A builder at a spot: the floor from the spot to the right and down.
function createGermanBuilding(x, y)
  local id = randNbr(9999999)
  player.buildings[#player.buildings + 1] = { name = "germanBuilding", x = x, y = y, rotation = 0, cheeseID = id }
  player.groundType[#player.groundType + 1] = { name = "concrete", x = x, y = y, width = 320, length = 490, cover = 75, cheeseID = id, radius = 0, midpoint = 0 }
end
function createSandBagWall2(x, y)
  local id = randNbr(9999999)
  player.placeables[#player.placeables + 1] = { name = "sandBags", x = x, y = y, size = 14, rotation = 0, cheeseID = id }
  player.groundType[#player.groundType + 1] = { x = x - 40, y = y - 60, width = 30, length = 120, cover = 51, cheeseID = id, radius = 0, midpoint = 0 }
end
function createRoer() made.roer = (made.roer or 0) + 1 end
local field = 0
function createMNB2Map() field = field + 1 end
function generateBiome() made.game = (made.game or 0) + 1 end
local function fresh(kind)
  player = { gameType = kind, gainz = 1, shuffleMaps = 0, landed = 0, snowDay = 0, endLine = 12600, bcModfieldIncrease = 10,
    groundType = {}, deco = {}, placeables = {}, buildings = {}, forest = {}, rocks = {}, leaves = {}, bgPatch = {},
    road = {}, lootables = {}, deployedTroops = {}, deployedVehicles = {}, skill = {}, bc = {} }
end
fresh(1)
local auras = {}
QM = { Buffs = { hold_with = function(fn) auras[#auras + 1] = fn end, define = function() end } }
--RUNTIMES--
local Mt, Map = QM.Maps, QM.Map
local built = {}
QM.Events.on("map_type_built", function(id, seed) built[#built + 1] = id .. "#" .. seed end)

-- qm.toml's tables, as the loader hands them over.
local alleys = { name = "Old City alleys", length = 8000, background = "bgCologne", snow = false,
  ground = { spots = 30, mud = 2, leaves = 99999 },
  roads = { { kind = "cobble", count = 2, from = 700, to = 3000 } },
  buildings = { { object = "smallHouse", count = 4, layout = "rows", from = 3200 }, { object = "germanBuilding", count = 4, layout = "blocks", from = 4500 } },
  rooftops = { chance = 100, on = { "germanBuilding" } },
  trees = 5, rocks = 3 }
QM.Data.apply("ir", { map_types = { alleys = alleys, riverside = { start = "roer", length = 5000 } },
  map = { types = { { type = "alleys", weight = 1 } } } })
check(Mt.types["ir:alleys"] and Mt.find("alleys") == Mt.types["ir:alleys"] and Mt.find("riverside", "ir").start == "roer", "types by id and key")
check(#Mt.classics == 1 and Mt.installed, "Classic's list, installed")

-- Classic: the type instead of the game's field.
local s0 = state
createMNB2Map()
local p = player
check(field == 0 and p.qmMapType == "ir:alleys" and type(p.qmMapSeed) == "number", "built: " .. tostring(p.qmMapType))
check(p.endLine == 8000, "its length, not stretched on Classic: " .. tostring(p.endLine))
check(#p.road >= 2 and p.road[1].name == "cobbleRoad" and cleared == #p.road, "roads laid and cleared: " .. #p.road)
local pebbles, odd = 0, nil
for _, d in ipairs(p.deco) do
  if d.imunity == 1 then
    pebbles = pebbles + 1
    if not (d.name:match("^roadPebble[123]$") or d.name:match("^dirt[123]$")) then odd = d.name end
  end
end
check(pebbles == 100 * #p.road and odd == nil, "the game's road pebbles and dirt: " .. pebbles .. " " .. tostring(odd))
local plan = Mt.plan(Mt.types["ir:alleys"], p.qmMapSeed, 8000)
check(#plan.buildings == 8 and #p.buildings == #plan.buildings, "every building: " .. #p.buildings)
-- Each building's floors are centred on its plan spot, whether its builder chose the spot or not.
for i, b in ipairs(plan.buildings) do
  local e = p.buildings[i]
  local box = e.qmBox
  check(box and math.abs((box[1] + box[3]) / 2 - b.x) < 0.01 and math.abs((box[2] + box[4]) / 2 - b.y) < 0.01,
    "building " .. i .. " centred")
end
local house = p.buildings[1]
local floor
for _, g in ipairs(p.groundType) do if g.cheeseID == house.cheeseID then floor = g end end
check(floor and floor.x == house.x - 130 and floor.y == house.y - 90, "a moved house keeps its floor under it")
local chair
for _, d in ipairs(p.deco) do if d.name == "chair" and d.qmGroup == house.qmGroup then chair = d end end
check(chair and chair.x == house.x + 20, "and what stood on it")
check(#p.qmRooftops == 4 and #Mt.rooftops() == 4, "a rooftop on each German building: " .. #p.qmRooftops)
local roof = p.placeables[#p.placeables]
check(roof.name == "sandBags" and roof.qmAura and roof.qmAura.buff == "highGround" and roof.qmAura.targets == "all", "sandbags up there, holding the high ground")
check(made.trees == 5 and made.rocks == 3 and made.mud == 2 and made.leaves == 1200, "scatter, capped: " .. tostring(made.leaves))
check(#p.bgPatch == 30 and p.snowDay == 0, "ground spots, no snow")
check(bg.file == "sprites/bgCologne.png", "its background: " .. tostring(bg.file))
check(p.deco[#p.deco].x == 8300, "deco to the end, so the length holds")
check(built[1] == "ir:alleys#" .. p.qmMapSeed, "map_type_built")
check(state == (((s0 * 48271) % 2147483647) * 48271) % 2147483647, "the game's random state is set back (two rolls: the pick, the seed)")

-- The same seed builds the same map.
local seed, xs = p.qmMapSeed, {}
for i, b in ipairs(p.buildings) do xs[i] = b.x .. "," .. b.y end
fresh(1)
Mt.build("ir:alleys", seed)
local same = #player.buildings == #xs
for i, b in ipairs(player.buildings) do same = same and xs[i] == b.x .. "," .. b.y end
check(same, "same seed, same map")

-- The game sets its background again as the battle starts: the type's comes back.
bg = { file = "sprites/bg.png" }
QM.Events.emit("battle_start")
check(bg.file == "sprites/bgCologne.png" and QM.Images.game("bg").file == "sprites/bg.png", "background held over the game's new one")

-- "game" in Classic's list: the game's own field, and the type's images let go.
Mt.classic("ir", { { type = "game" } })
fresh(1)
createMNB2Map()
check(field == 1 and player.qmMapType == nil and bg.file == "sprites/bg.png", "the game's field")

-- Campaign: an entry names the type as its builder.
QM.Campaign.add("ir", { maps = { { where = { steps = { 1, 2 } }, builder = "riverside" }, { where = { steps = { 3, 3 } }, builder = "alleys", snow = true } } })
fresh(0)
generateBiome()
check(player.qmMap == "ir:riverside" and player.qmMapType == "ir:riverside" and made.roer == 1, "Campaign: a type with the game's start")
check(player.endLine == 5500, "stretched by the battle: " .. player.endLine)
check(player.shuffledMap == QM.Campaign.BUILDERS.roer[2], "the start's map sounds")
check(__qm_roer(false) == true, "Roer's river checks go by the type's start")
fresh(0)
player.gainz = 3
generateBiome()
check(player.qmMap == "ir:alleys" and player.snowDay == 1, "the entry's snow over the type's")
-- Known as the type's groups go down.
local snow_then
Mt.Groups = { prepare = function() end, build = function() snow_then = player.snowDay end }
Mt.types["ir:alleys"].groups = {}
fresh(0)
player.gainz = 3
generateBiome()
check(snow_then == 1, "the groups know of the entry's snow")
Mt.Groups, Mt.types["ir:alleys"].groups = nil, nil
-- [campaign] snow = "patchy": the patches stay.
QM.Campaign.add("winter", { snow = "patchy" })
fresh(0)
player.gainz = 9
player.bgPatch = { { name = "bg3" } }
generateBiome()
check(player.qmSnow == "patchy" and player.snowDay == 1 and #player.bgPatch == 1, "[campaign] snow = \"patchy\": " .. tostring(player.qmSnow))
QM.Campaign.add("winter", {})
QM.Images.release("snow")
made.game = nil
fresh(0)
player.gainz = 9
generateBiome()
check(player.qmMap == nil and player.qmMapType == nil and made.game == 1, "elsewhere, the game's")

-- QM.Map: a building whose builder picks its spot, put at a spot, clears what was there.
fresh(1)
player.deco[1] = { name = "crate", x = 2000, y = 400 }
local e = Map.place("smallHouse", 2000, 400)
check(e and e.x == 2000 and e.y == 400 and #player.groundType == 1, "moved to the spot")
check(#player.deco == 1 and player.deco[1].name == "chair", "the crate under it is gone")

-- The gun a bunker's builder puts in it goes where the bunker goes, and round with it.
function createBunker()
  player.buildings[1] = { name = "bunker1", x = 9000, y = 200, rotation = 0, cheeseID = 77 }
  player.groundType[#player.groundType + 1] = { name = "concrete", x = 8900, y = 100, width = 200, length = 200, cover = 75, cheeseID = 77, radius = 0, midpoint = 0 }
  player.deployedVehicles[#player.deployedVehicles + 1] = { tag = "zb60", x = 9040, y = 200 }
end
fresh(1)
player.deployedVehicles[1] = { tag = "tiger", x = 50, y = 60 }
local bk = Map.place("woodBunker", 2000, 400)
local gun = player.deployedVehicles[2]
check(bk and gun.x == 2040 and gun.y == 400 and player.deployedVehicles[1].x == 50, "the gun in the bunker: " .. gun.x)
Map.turn(bk, 1)
check(math.abs(gun.x - 2000) < 0.01 and math.abs(gun.y - 440) < 0.01, "turned with it")
Map.undo(bk)
check(#player.deployedVehicles == 1 and #player.buildings == 0, "a bunker taken back takes its gun")

-- A type's buildings keep off the ones its start's builder put down.
QM.Campaign.BUILDERS.test_town = { "createTestTown", 1 }
function createTestTown() for x = 800, 2400, 400 do Map.place("smallHouse", x, 360) end end
Mt.define("ir:town", { length = 6000, start = "test_town", buildings = { { object = "smallHouse", count = 6, layout = "scatter", from = 600, to = 5500 } } })
for seed = 1, 12 do
  fresh(1)
  Mt.build("ir:town", seed)
  for i = 6, #player.buildings do
    for j = 1, 5 do
      local a, b = player.buildings[i].qmBox, player.buildings[j].qmBox
      check(not (a[1] < b[3] and a[3] > b[1] and a[2] < b[4] and a[4] > b[2]), "seed " .. seed .. ": building " .. i .. " on the start's " .. j)
    end
  end
  check(#player.buildings > 6, "seed " .. seed .. ": some fit: " .. #player.buildings)
end

-- The game's hedges line trees and rocks up; none is left in a building.
local had_hedge = createHedge
createHedge = function(n) for _, l in ipairs({ "forest", "rocks" }) do for _, o in ipairs(player[l]) do o.x = player.buildings[1].x end end end
Mt.define("ir:hedged", { length = 6000, hedges = 1, trees = 2, buildings = { { object = "smallHouse", count = 1, layout = "rows", rows = { 360 }, from = 1900, to = 3000 } } })
createTree = function(n) player.forest = { { x = 100, y = 360 }, { x = 700, y = 60 } } end
fresh(1)
Mt.build("ir:hedged", 4)
check(#player.buildings == 1 and player.forest[1].x == 100 and player.forest[2].x == player.buildings[1].x, "a tree back from the house, the other in the hedge: " .. player.forest[1].x .. " " .. player.forest[2].x)
createHedge = had_hedge

-- Streets along the map: the road image turned, end to end; crossings and empty lots listed;
-- trees the scatter put on a street moved beside it.
Mt.define("ir:grid", { length = 6000, roads = { { kind = "cobble", along = true, rows = { 360 }, from = 0, to = 2500 }, { count = 1, from = 1000, to = 2000 } },
  buildings = { { object = "tinyHouse", count = 4, layout = "rows", rows = { 150 }, from = 3000, vacant = 100 } } })
createTree = function(n)
  for i = 1, n do player.forest[#player.forest + 1] = { x = 500 + i * 100, y = 360 } end
end
fresh(1)
check(Mt.build("ir:grid", 5), "the grid built")
local turned = 0
for _, r in ipairs(player.road) do
  if r.rotation == math.pi / 2 and r.y == 360 and r.name == "cobbleRoad" then turned = turned + 1 end
end
check(turned == 3, "a street 2500 long, three images end to end: " .. turned)
local cr = Mt.crossings()
check(#cr == 1 and cr[1].y == 360 and cr[1].x >= 1000 and cr[1].x <= 2000, "the crossing: " .. #cr)
check(#Mt.lots() == 4 and #player.buildings == 0, "four empty lots, no houses: " .. #Mt.lots())
Mt.define("ir:grid", { length = 6000, trees = 20, roads = { { along = true, rows = { 360 }, from = 0, to = 2500 } } })
fresh(1)
Mt.build("ir:grid", 5)
local on_street = 0
for _, t in ipairs(player.forest) do
  if t.x < 2500 and math.abs(t.y - 360) < 80 then on_street = on_street + 1 end
end
check(#player.forest == 20 and on_street == 0, "trees moved off the street: " .. on_street)

-- Objects keep off the buildings and each other, by the room their images take; on_roads ones
-- stand on a street, turned along it, on_roads = false ones keep off it.
local function img(w, h) return { getWidth = function() return w end, getHeight = function() return h end } end
cobbleRoad, dirtRoad, car = img(161, 1186), img(161, 1186), img(120, 60)
local function meet(a, b) return a[1] < b[3] and a[3] > b[1] and a[2] < b[4] and a[4] > b[2] end
Mt.define("ir:street", { length = 6000, roads = { { kind = "cobble", along = true, rows = { 360 } } },
  buildings = { { object = "smallHouse", count = 6, layout = "rows", rows = { 140, 580 }, from = 1000, to = 5000 } },
  objects = { { object = "car", count = 10, on_roads = false }, { object = "car", count = 6, on_roads = true } } })
fresh(1)
Mt.build("ir:street", 7)
local cars, bad, on_road = {}, nil, 0
for _, e in ipairs(player.placeables) do
  if e.name == "car" then
    local f = Map.footprint(e, "placeables")
    for _, b in ipairs(player.buildings) do if meet(f, b.qmBox) then bad = "on a house" end end
    for _, o in ipairs(cars) do if meet(f, o) then bad = "on another car" end end
    if f[2] < 440 and f[4] > 280 then
      on_road = on_road + 1
      if math.abs(math.cos(e.rotation)) < 0.95 then bad = "across the street" end
      if f[2] < 280 or f[4] > 440 then bad = "half off the street" end
    end
    cars[#cars + 1] = f
  end
end
check(#player.buildings == 6 and #cars == 16 and on_road == 6 and bad == nil, "cars: " .. #cars .. " " .. on_road .. " " .. tostring(bad))

-- Unset, things a street has stand on it now and then (turned along it); the rest keep off.
Mt.define("ir:street2", { length = 6000, roads = { { kind = "cobble", along = true, rows = { 360 } } },
  objects = { { object = "car", count = 24 }, { object = "trench", count = 6 } } })
fresh(1)
Mt.build("ir:street2", 11)
local cars2, along2, trench_on = 0, 0, 0
for _, l in ipairs({ "placeables", "deco" }) do
  for _, e in ipairs(player[l]) do
    local f = Map.footprint(e, l)
    local on = f and f[2] < 440 and f[4] > 280
    if e.name == "car" and on then
      cars2 = cars2 + 1
      if math.abs(math.cos(e.rotation)) > 0.95 then along2 = along2 + 1 end
    elseif e.qmObject == "trench" and on then
      trench_on = trench_on + 1
    end
  end
end
check(cars2 >= 3 and cars2 <= 16 and along2 == cars2 and trench_on == 0, "street things: " .. cars2 .. " " .. along2 .. " " .. trench_on)

-- A house with a door (its structures profile) is turned to face the street: the row below it
-- half a turn, with its floor and what stood on it; the row above as built.
QM.Structures.define("smallHouse", { zones = { { kind = "wall", line = { { -130, 90 }, { 130, 90 } } },
  { kind = "door", line = { { -20, 90 }, { 20, 90 } } } } }, "ir")
Mt.define("ir:doors", { length = 4000, roads = { { kind = "cobble", along = true, rows = { 360 } } },
  buildings = { { object = "smallHouse", count = 4, layout = "rows", rows = { 140, 580 }, from = 1000, to = 3000 } } })
fresh(1)
Mt.build("ir:doors", 3)
local up, down, moved = 0, 0, true
for _, b in ipairs(player.buildings) do
  local half_turn = math.abs(math.cos(b.rotation or 0) + 1) < 1e-6
  local d = QM.Structures.doors(b)[1]
  local floor, chair
  for _, g in ipairs(player.groundType) do if g.cheeseID == b.cheeseID then floor = g end end
  for _, o in ipairs(player.deco) do if o.name == "chair" and o.qmGroup == b.qmGroup then chair = o end end
  moved = moved and floor and math.abs(floor.x - (b.x - 130)) < 1e-6 and math.abs(floor.y - (b.y - 90)) < 1e-6
  if b.y < 360 and not half_turn and d.ny > 0.99 and math.abs(chair.x - (b.x + 20)) < 1e-6 then up = up + 1 end
  if b.y > 360 and half_turn and d.ny < -0.99 and math.abs(chair.x - (b.x - 20)) < 1e-6 then down = down + 1 end
end
check(#player.buildings == 4 and up == 2 and down == 2 and moved, "doors to the street: " .. up .. " " .. down .. " " .. tostring(moved))
QM.Structures.define("smallHouse", nil)

-- A rooftop too big for its roof is turned to fit, then made smaller.
sandBags = img(60, 300)
Mt.define("ir:roofs", { length = 4000, buildings = { { object = "smallHouse", count = 2, layout = "rows", rows = { 360 }, from = 1000, to = 3000 } },
  rooftops = { chance = 100, on = { "smallHouse" } } })
fresh(1)
Mt.build("ir:roofs", 3)
local roofs, inside = 0, true
for _, e in ipairs(player.placeables) do
  if e.name == "sandBags" then
    roofs = roofs + 1
    local f = Map.footprint(e, "placeables")
    local on = false
    for _, b in ipairs(player.buildings) do
      local h = b.qmBox
      if f[1] >= h[1] and f[3] <= h[3] and f[2] >= h[2] and f[4] <= h[4] then on = true end
    end
    inside = inside and on and math.abs(math.sin(e.rotation)) > 0.99
  end
end
check(roofs == 2 and inside, "rooftops turned and kept on their roofs: " .. roofs)

-- Camouflage nets stay where the game hangs them, inside a building too: a net is what keeps
-- soldiers off Classic's troop count, and a building doesn't.
camNet_roof = img(300, 180)
function createMNB2CamNet(x, y)
  player.buildings[#player.buildings + 1] = { name = "camNet", x = x, y = y, rotation = math.pi / 2, radius = 100, cheeseID = 5 }
end
function deployFieldCamNet(d) d.lootNet = 0 createMNB2CamNet(d.x, d.y) end
QM.Events.emit("game_loaded")
fresh(1)
Map.place("smallHouse", 2000, 400)
local nets = function() local n = {} for _, b in ipairs(player.buildings) do if b.name == "camNet" then n[#n + 1] = b end end return n end
local inner = { x = 2000, y = 400, lootNet = 1, playerControlled = 0 }
deployFieldCamNet(inner)
check(inner.lootNet == 0 and #nets() == 1 and nets()[1].x == 2000 and nets()[1].y == 400, "hung inside the house, where he stands")
deployFieldCamNet({ x = 2200, y = 400, lootNet = 1 })
check(#nets() == 2 and nets()[2].x == 2200 and nets()[2].y == 400, "over the wall, left there: " .. nets()[2].x)
check(Map.in_building(2000, 400) and not Map.in_building(2600, 400), "in_building")

-- Fortified floors: the game draws one about its plain floor's middle, so the box car's bigger
-- picture is moved to be centred on the wagon; one of the same size is left alone, and so is a
-- picture a mod placed.
local tf = {}
QM.Sprites = {
  setTransform = function(i, t) tf[i] = t and { offset = t.offset, rotate = 0 } or nil return true end,
  transformOf = function(i) return tf[i] end,
}
boxCar_floor, fortified_boxCar_floor = img(109, 348), img(232, 425)
church_floor, fortified_church_floor = img(945, 437), img(945, 437)
QM.Events.emit("game_loaded")
local bc = tf[fortified_boxCar_floor]
check(bc and bc.offset[1] == -61.5 and bc.offset[2] == -38.5, "the box car's fortified floor centred")
check(tf[fortified_church_floor] == nil, "the church's left alone")
QM.Events.emit("battle_start")
check(tf[fortified_boxCar_floor].offset[1] == -61.5, "centred again, not moved twice")
tf[fortified_boxCar_floor] = { offset = { 5, 5 }, rotate = 0 }
QM.Events.emit("game_loaded")
check(tf[fortified_boxCar_floor].offset[1] == 5, "a mod's place is kept")
-- A building the game can fortify without a picture of it (drawFiles.lua draws nil).
barn_floor, magdeburgHouse_floor, workshop_floor = img(300, 200), img(240, 203), img(340, 253)
fortified_workshop_floor = nil
QM.Events.emit("battle_start")
check(fortified_barn_floor == barn_floor and fortified_magdeburgHouse_floor == magdeburgHouse_floor,
  "a fortified barn and Magdeburg house are drawn as their floors")
check(fortified_workshop_floor ~= nil, "and the workshop has a picture")
check(fortified_church_floor ~= church_floor, "the game's own pictures are left")

-- Snow: true is snowy ground, snow falling anywhere and no grass or mud patches; "patchy"
-- keeps the patches and mud; false is the plain ground where the step's would be snowy.
QM.Sprites.matchSize = function() end
QM.Images.release("map_type")
fresh(1)
player.bgPatch = { { name = "bg3" }, { name = "brestRoad" } }
player.deco = { { name = "mudSpot2", cheeseID = 7 }, { name = "chair" } }
player.groundType = { { name = "mud", cheeseID = 7 } }
Mt.snow(player, "patchy")
check(player.snowDay == 1 and __qm_snowing() and #player.bgPatch == 2 and #player.deco == 2, "patchy: snowing, patches and mud kept")
check(bg.file == "sprites/bgSnow.png", "patchy: snowy ground")
Mt.snow(player, true)
check(#player.bgPatch == 1 and player.bgPatch[1].name == "brestRoad" and #player.deco == 1 and #player.groundType == 0,
  "snow: grass and mud gone, the mud's ground too")
QM.Events.emit("battle_end")
check(bg.file == "sprites/bg.png", "the game's ground after the battle")
QM.Events.emit("battle_start")
check(bg.file == "sprites/bgSnow.png", "held again on a field kept for the next battle")
Mt.snow(player, false)
check(player.snowDay == 0 and not __qm_snowing() and bg.file == "sprites/bg.png", "no snow")
QM.Events.emit("battle_end")
bg = { file = "sprites/bgSnow.png" }
player.gameType, player.gainz = 0, 200
Mt.snow(player, false)
check(bg.file == "sprites/bg.png", "no snow at an Ardennes step: the plain ground")
player.qmSnow = nil
QM.Events.emit("battle_end")
QM.Events.emit("battle_start")
check(bg.file == "sprites/bgSnow.png", "a new map without snow: the game's ground")
done()
"##,
    );
}

/// The AI hook: hooks called at their rate for the soldiers and vehicles their filters pick
/// (not the dead), off, a failing hook; move, hold and a pose held against a game AI that walks
/// home, stands idle and looks for targets; a target through the game's own choice (the mark
/// set back), a vehicle as a soldier's target; a vehicle's engage redirected to the ordered
/// target, of either kind, and engaged when the game chose none; a vehicle's hold and move;
/// 200 soldiers with a hook and 50 orders under 1 ms a frame, the calls spread over frames.
#[test]
fn ai_hook() {
    run(
        &["ai_runtime.lua"],
        r##"
player = { deployedTroops = {}, deployedVehicles = {} }
stub_off = false
ai_calls = {}
vs_log = {}
function los3(a, b) return not b.hidden end
local function live(e) return e.dead == 0 and e.health > 0 end
-- Whom the game fires at: nobody who is down.
local function foe(e) return e.dead == 0 and e.health > 10 end
-- The game's choice of target: kept while he aims at one alive; else one marked for him, else
-- the nearest. Each turn he is also sent home (his patrol).
function soldierAI(s, i)
  ai_calls[s] = (ai_calls[s] or 0) + 1
  s.targetx, s.targety = s.homex, s.homey
  -- As the game's: compared with 0, so a nil target stops him.
  if s.aim == 1 and s.targetPointer > 0 then
    for _, e in ipairs(s.vehicleTarget == 1 and player.deployedVehicles or player.deployedTroops) do
      if e.id == s.targetPointer and foe(e) then return end
    end
  end
  local best, bd
  -- A machine gunner lists every enemy he sees and takes the nearest; marks are not his.
  if s.spec == "gunner" then s.targetOpportunities = {} end
  for _, e in ipairs(player.deployedTroops) do
    if e.faction ~= s.faction and foe(e) then
      local d = (e.x - s.x) ^ 2 + (e.y - s.y) ^ 2
      if s.spec == "gunner" then
        s.targetOpportunities[#s.targetOpportunities + 1] = e.id
      elseif e.marked == s.id then
        d = -1
      end
      if not best or d < bd then best, bd = e, d end
    end
  end
  if best then s.targetPointer, s.vehicleTarget, s.aim, s.state = best.id, 0, 1, "aim" end
end
local function step_to(e, speed, dt)
  if not e.targetx then return end
  local dx, dy = e.targetx - e.x, e.targety - e.y
  local d = math.sqrt(dx * dx + dy * dy)
  if d > 0.5 then
    local st = math.min(d, speed * dt)
    e.x, e.y = e.x + dx / d * st, e.y + dy / d * st
  end
end
function infantryUpdate(dt)
  if stub_off then return end
  for i, s in ipairs(player.deployedTroops) do
    if live(s) then
      s.stateTimer = math.max(0, (s.stateTimer or 0) - dt)
      if s.stateTimer <= 0 and s.state ~= "aim" then s.state = "idle" end
      s.temporaryStop = math.max(0, (s.temporaryStop or 0) - dt)
      s.actionTimer = (s.actionTimer or 0) - dt
      if s.actionTimer <= 0 then s.actionTimer = 0.5 soldierAI(s, i) end
      if s.temporaryStop <= 0 then step_to(s, 100, dt) end
    end
  end
end
function vehicleVsInfantry(v, k)
  vs_log[#vs_log + 1] = { v = v, kind = "infantry", k = k }
  v.targetPointer, v.vehicleTarget = player.deployedTroops[k].id, 0
end
function vehicleVsVehicle(v, k)
  vs_log[#vs_log + 1] = { v = v, kind = "vehicle", k = k }
end
-- A vehicle's turn every 1.5 s: home, and the nearest enemy soldier within its range.
function vehicleUpdate(dt)
  if stub_off then return end
  for _, v in ipairs(player.deployedVehicles) do
    v.temporaryStop = math.max(0, (v.temporaryStop or 0) - dt)
    v.actionTimer = (v.actionTimer or 0) - dt
    if v.actionTimer <= 0 then
      v.actionTimer = 1.5
      v.targetx, v.targety = v.homex, v.homey
      local best, bd
      for k, e in ipairs(player.deployedTroops) do
        if e.faction ~= v.faction and live(e) then
          local d = (e.x - v.x) ^ 2 + (e.y - v.y) ^ 2
          if d < (v.range or 400) ^ 2 and (not best or d < bd) then best, bd = k, d end
        end
      end
      if best then vehicleVsInfantry(v, best) end
    end
    if v.temporaryStop <= 0 then step_to(v, 60, dt) end
  end
end
local function soldier(id, faction, x, y, spec, tag)
  return { id = id, faction = faction, tag = tag or faction, spec = spec or "rifleman", x = x, y = y,
    homex = x, homey = y, health = 100, dead = 0, actionTimer = 0, aim = 0, state = "idle" }
end
--RUNTIMES--
local AI = QM.AI
local DT = 0.05
local function frames(n, fn)
  for _ = 1, n do
    vehicleUpdate(DT)
    infantryUpdate(DT)
    if fn then fn() end
  end
end
local function near(a, b, tol) return math.abs(a - b) <= (tol or 1e-6) end

local a1 = soldier(1, "allied", 0, 0)
local a2 = soldier(2, "allied", 0, 50, "sniper")
local x1 = soldier(3, "axis", 200, 0, "rifleman", "volksgrenadier")
local x2 = soldier(4, "axis", 600, 0)
player.deployedTroops = { a1, a2, x1, x2 }

-- Hooks.
check(not AI.installed, "nothing wrapped before it is used")
local calls, dts = {}, {}
local h1 = AI.on({ side = "axis" }, function(s, dt) calls[s] = (calls[s] or 0) + 1 dts[#dts + 1] = dt end, 2)
check(AI.installed, "wrapped with the first hook")
local sn, vg, base = 0, 0, 0
local h2 = AI.on({ class = { "sniper", "mg" } }, function(s) check(s == a2, "the class's") sn = sn + 1 end)
local h3 = AI.on({ unit = "volksgrenadier", side = "axis" }, function(s) check(s == x1, "the unit's") vg = vg + 1 end, 4)
local h4 = AI.on({ unit = "base", side = { "axis" } }, function(s) check(s == x2, "the side's base unit") base = base + 1 end)
frames(100)
check(calls[x1] and calls[x1] >= 9 and calls[x1] <= 11 and calls[x2] >= 9 and calls[x2] <= 11,
  "twice a second for 5 s: " .. tostring(calls[x1]) .. ", " .. tostring(calls[x2]))
check(not calls[a1] and not calls[a2], "the side's only")
check(sn >= 9 and sn <= 11, "the default rate, 2: " .. sn)
check(vg >= 19 and vg <= 21, "4 a second: " .. vg)
check(base >= 9 and base <= 11, "base: " .. base)
for i = 3, #dts do check(near(dts[i], 0.5, 0.051), "dt the time since his last call: " .. dts[i]) end
x2.dead = 1
local c2 = calls[x2]
frames(20)
check(calls[x2] == c2, "not the dead")
x2.dead = 0
check(AI.off(h1) and not AI.off(h1), "off, once")
local c1 = calls[x1]
frames(20)
check(calls[x1] == c1, "no calls after off")
AI.off(h2) AI.off(h3) AI.off(h4)
local h5 = AI.on({}, function() error("boom") end, 30)
local ran = 0
local h6 = AI.on({}, function() ran = ran + 1 end)
frames(10)
check(ran > 0, "a failing hook leaves the others")
AI.off(h5) AI.off(h6)
local h7 = AI.on({}, function() end, 100)
check(#AI.hooks == 1 and AI.hooks[1].rate == 30, "a rate over 30 is 30")
AI.off(h7)
check(AI.on({}, "fn") == nil and #AI.hooks == 0, "a hook needs a function")

-- Move: held against his patrol home.
for _, s in ipairs(player.deployedTroops) do s.aim = 0 s.state = "idle" end
a1.x, a1.y = 0, 0
check(AI.move(a1, 300, 0), "move")
check(a1.targetx == 300 and a1.state == "idle", "as the player's order: at once")
frames(20)
check(a1.x > 50, "walking to the order, not home: " .. a1.x)
local done_at
frames(100, function() if not done_at and AI.order(a1) == nil then done_at = a1.x end end)
check(done_at and near(done_at, 300, 10), "there, and the order done: " .. tostring(done_at))

-- A route hook: the move goes by its spots first.
AI.on_route(function(who, x, y) if who == a1 and x == 0 then return { { 150, 120 } } end end, "t")
check(AI.move(a1, 0, 0) and a1.targetx == 150 and a1.targety == 120, "heading for the route's first spot")
local lowest = 0
local back
frames(200, function()
  if a1.y > lowest then lowest = a1.y end
  if not back and AI.order(a1) == nil then back = a1.x end
end)
check(lowest > 100 and back and near(back, 0, 10), "by the spot, then there: " .. lowest .. " " .. tostring(back))
check(AI.route(a2, 0, 0) == nil, "no route for others: straight there")
AI.routes = {}

-- Hold: where he is, for 2 s, still fighting.
a1.homex = -500
check(AI.hold(a1, 2), "hold")
local hx, n1 = a1.x, ai_calls[a1] or 0
frames(30)
check(near(a1.x, hx, 0.5), "held: " .. a1.x .. " from " .. hx)
check((ai_calls[a1] or 0) > n1, "still looking for targets")
frames(60)
check(a1.x < hx - 20 and AI.order(a1) == nil, "after 2 s his patrol again: " .. a1.x)

-- A pose: observe for 1 s, not fighting, against the game's idle.
local n2 = ai_calls[a2] or 0
check(AI.state(a2, "observe", 1), "state")
check(a2.state == "observe", "at once")
frames(10)
check(a2.state == "observe" and (ai_calls[a2] or 0) == n2, "held, and no turns to fight")
frames(15)
check(a2.state ~= "observe" and AI.order(a2) == nil and (ai_calls[a2] or 0) > n2, "back after 1 s: " .. a2.state)
check(not AI.state(a2, "kneel"), "a pose of the game's only")
check(AI.state(a2, "aim") and AI.order(a2).state == "aim", "aim")
check(AI.state(a2, nil) and AI.order(a2) == nil, "nil clears the pose")

-- Target: through the game's own choice, as a mark for him; the mark set back.
a1.x, a1.y, a1.homex, a1.homey = 0, 0, 0, 0
a1.aim = 0
frames(12)
check(a1.targetPointer == x1.id, "the game's own: the nearest")
x2.marked = 7
check(AI.target(a1, x2), "target")
check(not AI.target(a1, a2), "not one of his own side")
frames(12)
check(a1.targetPointer == x1.id and a1.aim == 1, "the ordered one past the distance he sees at: he goes on firing at his own")
x2.flagged = 5
frames(45)
check(a1.targetPointer == x2.id and a1.aim == 1, "spotted: the ordered one, over the nearer")
check(x2.marked == 7, "the mark set back")
check(AI.order(a1).target == x2, "order")
x2.dead = 1
frames(1)
check(AI.order(a1) == nil, "a dead target: the order dropped")
x2.dead = 0
-- One who is down is no target: the game fires at nobody with 10 health or less.
AI.target(a1, x2)
x2.health = 10
frames(1)
check(AI.order(a1).target == x2, "a target who goes down: the order waits")
frames(45)
check(a1.targetPointer == x1.id, "and he fires at another: " .. tostring(a1.targetPointer))
check(not AI.target(a2, x2) and AI.order(a2) == nil, "one who is down: refused")
x2.health, x2.flagged = 100, 5
frames(45)
check(a1.targetPointer == x2.id, "up again: the ordered one")
AI.clear(a1)

-- A machine gunner: his own look around, not marks; the ordered one kept once it finds him.
local g = soldier(9, "allied", 0, 100, "gunner")
player.deployedTroops = { g, x1, x2 }
frames(12)
check(g.targetPointer == x1.id and #g.targetOpportunities == 2, "the game's own: the nearest of those he found")
check(AI.target(g, x2), "a gunner's target")
frames(12)
check(g.targetPointer == x2.id and g.aim == 1 and #g.targetOpportunities == 1 and g.targetOpportunities[1] == x2.id,
  "the ordered one, the only one he keeps: " .. tostring(g.targetPointer))
AI.clear(g)
-- A target lost to nil while he aims: no target, so the game's check does not stop on it.
g.targetPointer, g.aim, g.targetOpportunities = nil, 1, {}
frames(12)
check(g.targetPointer == x1.id and g.aim == 1, "nil set back to none, then the game's own: " .. tostring(g.targetPointer))
-- The fix to the game's gunner code. As the game's: weaponFiring takes list[randNbr(#list)]
-- (randNbr(0) is 1) and infantryVsInfantry the nearest, list[0] when there is none.
function weaponFiring(idz)
  local s = player.deployedTroops[idz]
  if s.spec == "gunner" then s.targetPointer = s.targetOpportunities[math.max(#s.targetOpportunities, 1)] end
  s.aim = 1
end
function infantryVsInfantry(dude)
  if dude.spec == "gunner" then
    local spot = 0
    for i = 1, #dude.targetOpportunities do spot = i end
    dude.targetPointer = dude.targetOpportunities[spot]
  end
end
AI.fix_gunners()
local fixed_fire = weaponFiring
AI.fix_gunners()
check(weaponFiring == fixed_fire, "the fix goes in once")
g.targetPointer, g.aim, g.targetOpportunities = x2.id, 1, {}
weaponFiring(1)
check(g.targetPointer == x2.id and g.aim == 1 and #g.targetOpportunities == 0, "an empty list: he keeps his target")
g.targetOpportunities = { x1.id }
weaponFiring(1)
check(g.targetPointer == x1.id, "a list: the game's pick")
g.targetOpportunities = {}
infantryVsInfantry(g)
check(g.targetPointer == x1.id and #g.targetOpportunities == 0, "the nearest of none: his own")
g.targetPointer = 0
infantryVsInfantry(g)
check(g.targetPointer == 0 and g.aim == 0, "none to keep: none, not nil")
player.deployedTroops = { a1, a2, x1, x2 }

-- A vehicle as a soldier's target; hidden: the game's own.
local tank = { id = 50, faction = "axis", tag = "panzer", x = 100, y = 300, homex = 100, homey = 300,
  health = 100, dead = 0, actionTimer = 1, range = 400, driver = 1, gunner = 0, pax = 0 }
player.deployedVehicles = { tank }
check(not AI.is_vehicle(a1) and AI.is_vehicle(tank), "is_vehicle")
tank.hidden = true
a1.aim = 0
AI.target(a1, tank)
frames(12)
check(a1.targetPointer == x1.id and a1.vehicleTarget == 0, "out of sight: the game's choice")
tank.hidden = nil
a1.aim = 0
frames(12)
check(a1.targetPointer == 50 and a1.vehicleTarget == 1 and a1.aim == 1 and a1.state == "aim", "in sight: aimed at the vehicle")
-- Empty vehicles, by the game's rule for its soldiers.
tank.driver = 0
frames(1)
check(AI.order(a1) == nil, "the vehicle emptied: the order dropped")
check(not AI.target(a1, tank), "an empty vehicle: refused")
tank.tag = "m10"
check(AI.target(a1, tank), "an empty m10: the game still fires at it")
tank.tag, tank.driver = "panzer", 1
local cart = { id = 52, faction = "axis", tag = "horseCart", driver = 1, gunner = 0, pax = 0, health = 100, dead = 0 }
player.deployedVehicles = { tank, cart }
check(not AI.target(a1, cart), "a horse cart with no gunner: refused")
cart.gunner = 1
check(AI.worth(cart) and AI.target(a1, cart), "with its gunner: taken")
player.deployedVehicles = { tank }
AI.clear(a1)
check(AI.order(a1) == nil, "clear")

-- A vehicle's engage: the game's nearest, then the ordered one in its place, once a turn.
vs_log = {}
frames(32)
check(#vs_log == 1 and vs_log[1].k == 2, "the game's own: the nearest")
AI.target(tank, a1)
vs_log = {}
frames(32)
check(#vs_log == 1 and vs_log[1].kind == "infantry" and vs_log[1].k == 1 and tank.targetPointer == a1.id, "redirected to the ordered one, once")
tank.range = 10
vs_log = {}
frames(32)
check(#vs_log == 1 and vs_log[1].k == 1, "engaged when the game chose none")
local jeep = { id = 51, faction = "allied", tag = "jeep", x = 300, y = 300, homex = 300, homey = 300,
  health = 100, dead = 0, actionTimer = 100 }
player.deployedVehicles = { tank, jeep }
tank.range = 400
check(AI.target(tank, jeep), "a vehicle")
vs_log = {}
frames(32)
check(#vs_log == 1 and vs_log[1].kind == "vehicle" and vs_log[1].k == 2 and tank.vehicleTarget == 1, "to vehicleVsVehicle")
check(not AI.state(tank, "observe"), "a vehicle has no poses")

-- A vehicle's hold and move.
tank.homex = 1000
AI.hold(tank, 1)
local tx = tank.x
frames(18)
check(near(tank.x, tx, 0.5) and tank.temporaryStop >= 0.4, "held")
AI.move(tank, 100, 600)
local moved
frames(160, function() if not moved and not (AI.order(tank) or {}).move then moved = { tank.x, tank.y } end end)
check(moved and near(moved[2], 600, 20), "moved there, the move done: " .. tostring(moved and moved[2]))
AI.clear(tank)

-- 200 soldiers, a hook and 50 orders.
player.deployedVehicles = {}
local many = {}
for i = 1, 200 do many[i] = soldier(100 + i, i % 2 == 0 and "allied" or "axis", i * 5, 0) end
player.deployedTroops = many
for i = 1, 50 do AI.move(many[i], 5000, 0) end
local hits, per, most = 0, 0, 0
local hp = AI.on({}, function(s, dt) hits = hits + 1 per = per + 1 end)
stub_off = true
local t0 = os.clock()
for _ = 1, 200 do
  per = 0
  vehicleUpdate(DT)
  infantryUpdate(DT)
  if per > most then most = per end
end
local ms = (os.clock() - t0) * 1000 / 200
check(ms < 1, "under 1 ms a frame: " .. ms)
check(hits >= 3800 and hits <= 4200, "200 soldiers twice a second for 10 s: " .. hits)
check(most <= 40, "spread over frames: at most " .. most .. " in one")
AI.off(hp)
done()
"##,
    );
}

/// QM.Resources: kept per soldier and for the commander, regen and drain, costs on skills,
/// abilities and weapons, buff drains, bars, and the fields a save keeps.
#[test]
fn resources() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "buffs_runtime.lua",
            "vehicles_runtime.lua",
            "weapons_runtime.lua",
            "skills_runtime.lua",
            "abilities_runtime.lua",
            "resources_runtime.lua",
        ],
        r##"
function randNbr(n) return 1 end
love = { math = { random = function() return 0.5 end }, graphics = {} }
drawn = {}
function love.graphics.setColor() end
function love.graphics.rectangle(mode, x, y, w, h) drawn[#drawn + 1] = { x = x, y = y, w = w, h = h } end
function love.graphics.print(t, x, y) drawn[#drawn + 1] = { text = t, x = x, y = y } end
floats = {}
function floatyText(d, t) floats[#floats + 1] = t end
anounced = {}
function anounceStuff(t) anounced[#anounced + 1] = t end
buffSound = { clone = function() return { play = function() end } end }
poop = buffSound
function buffer(dude, t) dude.buff[#dude.buff + 1] = { buffType = t, buffTimer = 10 } end
function buffUpdate() end
function distanceCheck() return 0 end
function getActionTimer() return 1.5 end
function infantryUpdate(dt) end
function displayMousePromptIcons() end
-- The game's shots: a magazine round each call while he aims and has ammo.
fired = 0
local function fire(idz)
  local d = player.deployedTroops[idz]
  if d.weapon.ammo > 0 then d.weapon.ammo = d.weapon.ammo - 1 d.state = "fire" fired = fired + 1 end
end
weaponFiring = fire
weaponFiring2 = fire
specID = 1
function convertedId(id) return id end
function skillClick(n) gameclicks = (gameclicks or 0) + 1 end
player = { skill = {}, skillPick = {}, deployedTroops = {}, deployedVehicles = {}, screenx = 0, screeny = 0,
  gameState = 0, gameType = 2 }
for i = 1, 12 do player.skill[i] = { name = "", id = 0, rarity = 1, timer = 0 } end
showFaces = 1
--RUNTIMES--
local R = QM.Resources
local function soldier(faction, spec, tag, pc)
  local d = { x = 100 * (#player.deployedTroops + 1), y = 200, faction = faction, spec = spec, tag = tag or faction,
    health = 100, dead = 0, buff = {}, weapon = { tag = "m1", ammo = 8 }, playerControlled = pc and 1 or 0,
    id = #player.deployedTroops + 1, state = "aim", aim = 1 }
  table.insert(player.deployedTroops, d)
  return d
end
local a = soldier("allied", "sniper", nil, true)
local b = soldier("allied", "medic", "para", true)
local x = soldier("axis", "sniper")

-- Defined from qm.toml (QM.Data) and a faction (R.load with its side).
QM.Data.apply("ex", { resources = {
  battery = { max = 60, regen = -1, colour = { 120, 255, 120 }, classes = { "sniper" }, label = "Battery" },
  command = { scope = "commander", max = 10, start = 2, regen = 0.5 },
} })
R.load("fac", { stamina = { max = 100, start = 50, regen = 4, units = { "base" } } }, "allied")
check(R.find("ex:battery") and R.find("battery") == R.find("ex:battery"), "by its full id and its key")
check(R.find("command").label == "command" and R.find("battery").label == "Battery", "label: the key unless set")
check(R.get(a, "battery") == 60 and R.get(b, "battery") == nil and R.get(x, "battery") == 60, "classes: snipers of both sides")
check(R.get(a, "stamina") == 50 and R.get(b, "stamina") == nil and R.get(x, "stamina") == nil, "units and the faction's side")
check(R.get(nil, "command") == 2 and R.get(a, "command") == nil, "the commander's")
check(a.qmRes["ex:battery"] == 60 and player.qmRes["ex:command"] == 2, "kept on the soldier and the player (the save)")
check(R.set(a, "battery", 500) == 60 and R.give(a, "battery", -70) == 0 and R.set(a, "battery", 30) == 30, "0 to max")
check(R.can(a, { battery = 30 }) and not R.can(a, { battery = 31 }), "can")
local ok, short = R.can(a, { stamina = 10, battery = 40 })
check(not ok and short == "battery", "the one short")
check(not R.spend(a, { stamina = 10, battery = 40 }) and R.get(a, "stamina") == 50, "spend: all or nothing")
check(R.spend(a, { stamina = 10, battery = 5 }) and R.get(a, "stamina") == 40 and R.get(a, "battery") == 25, "spend: paid")
check(R.can(b, { battery = 5 }), "not his: costs him nothing")

-- Installed once the game's functions are there; regen and drain every 0.25 s.
check(R.installed, "installed")
for i = 1, 4 do infantryUpdate(0.25) end
check(math.abs(R.get(a, "battery") - 24) < 1e-9 and math.abs(R.get(a, "stamina") - 44) < 1e-9, "regen and drain: " .. R.get(a, "battery") .. " " .. R.get(a, "stamina"))
check(math.abs(R.get(nil, "command") - 2.5) < 1e-9, "the commander's regen")
x.health, x.dead = 0, 1
local xb = R.get(x, "battery")
infantryUpdate(1)
check(R.get(x, "battery") == xb, "the dead keep theirs")

-- A buff that drains: on while it is paid, off when it can't be.
QM.Buffs.define("ex:nods", { night_sight = 1, time = "lasting", drain = { battery = 4 } })
check(QM.Buffs.drains and QM.Buffs.defs["ex:nods"].drain.battery == 4, "drain kept")
QM.Buffs.give(a, "ex:nods")
R.set(a, "battery", 10)
infantryUpdate(1)
check(QM.Buffs.has(a, "ex:nods") and math.abs(R.get(a, "battery") - 5) < 1e-9, "drained: " .. R.get(a, "battery"))
infantryUpdate(1)
infantryUpdate(1)
check(not QM.Buffs.has(a, "ex:nods"), "off when short")
check(floats[#floats] == "Battery too low", "told: " .. tostring(floats[#floats]))
-- A held buff stays off until its drain for 5 s is there.
QM.Buffs.define("ex:goggles", { detect_bonus = 5, drain = { battery = 2 }, held_by = { classes = { "sniper" } } })
R.set(a, "battery", 1)
QM.Buffs.hold(a)
check(QM.Buffs.has(a, "ex:goggles"), "held")
infantryUpdate(1)
check(not QM.Buffs.has(a, "ex:goggles") and a.qmResOff and a.qmResOff["ex:goggles"], "off, and kept off")
QM.Buffs.hold(a)
check(not QM.Buffs.has(a, "ex:goggles"), "not held again while short")
R.set(a, "battery", 60)
infantryUpdate(0.25)
check(a.qmResOff == nil, "back once 5 s of drain is there")
QM.Buffs.hold(a)
check(QM.Buffs.has(a, "ex:goggles"), "held again")
QM.Buffs.defs["ex:goggles"].held_by = nil
QM.Buffs.held["ex:goggles"] = nil
QM.Buffs.hold(a)

-- A skill with a cost: refused when short, paid when it is used.
used = 0
QM.Skills.set({ class = "sniper", slot = 4, name = "Sprint", icon = "x", use = function() used = used + 1 end, cooldown = 10,
  cost = { stamina = 30 } })
QM.Skills.install()
R.set(a, "stamina", 20)
floats = {}
for k in pairs(R.told) do R.told[k] = nil end
a.skillUpgrade = 3
skillClick(4)
check(used == 0 and floats[1] == "stamina too low", "refused: " .. tostring(floats[1]))
R.set(a, "stamina", 50)
skillClick(4)
check(used == 1 and R.get(a, "stamina") == 20 and a.skill4Timer == 10, "used and paid")
check(QM.Skills.set({ class = "sniper", slot = 5, use = function() end, icon = "x", cost = { stamina = -1 } }).cost == nil, "a wrong cost is left out")
-- An ordnance skill: paid once its timer starts (thrown), not when armed.
QM.Skills.set({ class = "sniper", slot = 2, cost = { stamina = 10 }, cooldown = 30 })
gameclicks = 0
skillClick(2)
check(gameclicks == 1 and R.get(a, "stamina") == 20, "the game's skill runs; not paid yet")
skillClick(2)
check(#R.pending == 1, "pending once")
a.skill2Timer = 30
infantryUpdate(0.1)
check(R.get(a, "stamina") == 10 and #R.pending == 0, "paid when its timer started")

-- A radio call tried for longer than 30 s is still paid for when it goes through.
QM.Skills.set({ class = "sniper", slot = 3, cost = { stamina = 5 } })
skillClick(3)
a.callID = 1
for _ = 1, 40 do R.set(a, "stamina", 50) infantryUpdate(1) end
a.callID, a.skill3Timer = 0, 60
R.set(a, "stamina", 50)
infantryUpdate(0.1)
check(#R.pending == 0 and R.get(a, "stamina") == 45, "paid when it went through: " .. R.get(a, "stamina"))

-- A commander ability with a cost.
local n = QM.Abilities.define("ex:cas", { name = "CAS", use = function() return true end, cooldown = 60, cost = { command = 3 } })
player.skill[1] = { name = "CAS", id = n, rarity = 1, timer = 0 }
R.set(nil, "command", 2)
anounced = {}
_G["performPlayerSkill" .. n](1)
check(player.skill[1].timer == 0 and anounced[1] == "CAS: command too low", "ability refused: " .. tostring(anounced[1]))
R.set(nil, "command", 5)
_G["performPlayerSkill" .. n](1)
check(player.skill[1].timer == 60 and R.get(nil, "command") == 2, "ability used and paid")
-- A game ability given a cost: the game's runs, paid when its timer starts.
performPlayerSkill5 = function(slot) player.skill[slot].timer = 900 end
QM.Abilities.change("mortars", { cost = { command = 2 } })
QM.Abilities.apply()
player.skill[2] = { name = "Mortars", id = 5, rarity = 1, timer = 0 }
QM.Abilities.watch()
performPlayerSkill5(2)
QM.Abilities.watch()
check(player.skill[2].timer == 900 and R.get(nil, "command") == 0, "game ability paid")
player.skill[2].timer = 0
QM.Abilities.watch()
performPlayerSkill5(2)
check(player.skill[2].timer == 0, "game ability refused when short")

-- A weapon with a cost: each round paid; short, he does not fire.
QM.Weapons.set("m1", { cost = { stamina = 2 } })
R.set(a, "stamina", 5)
fired = 0
weaponFiring(1)
weaponFiring2(1)
check(fired == 2 and R.get(a, "stamina") == 1, "paid per round: " .. R.get(a, "stamina"))
a.state = "aim"
weaponFiring(1)
check(fired == 2 and a.aim == 0 and a.state == "idle" and a.actionTimer == 1.5, "short: not fired, as the gun not ready")
b.weapon.tag = "m1"
weaponFiring(2)
check(fired == 3, "not his resource: fires free")
QM.Weapons.clear("m1")

-- Bars: under the player's soldiers, over their faces, the commander's at the right.
drawn = {}
displayMousePromptIcons()
local under, face, cmd = 0, 0, 0
for _, r in ipairs(drawn) do
  if r.w == 32 and r.y == a.y + 23 then under = under + 1 end
  if r.w == 42 and r.y == 658 then face = face + 1 end
  if r.text == "command" then cmd = cmd + 1 end
end
check(under == 1 and face == 1 and cmd == 1, "bars drawn: " .. under .. " " .. face .. " " .. cmd)
player.gameType = 1
drawn = {}
displayMousePromptIcons()
face = 0
for _, r in ipairs(drawn) do if r.w == 42 then face = face + 1 end end
check(face == 0, "Classic has no faces")

-- A new battle starts at start; one loaded from a save keeps what it had.
R.set(a, "stamina", 7)
R.set(nil, "command", 9)
player.gameState = 1
QM.Events.tick()
player.gameState = 0
QM.Events.tick()
check(R.get(a, "stamina") == 50 and R.get(nil, "command") == 2, "reset at battle start: " .. R.get(a, "stamina"))
R.set(a, "stamina", 7)
player.gameState = 1
QM.Events.tick()
QM.Events.pendingLoad = "save"
player.gameState = 0
QM.Events.tick()
check(R.get(a, "stamina") == 7, "a loaded battle keeps its amounts")
done()
"##,
    );
}

/// Vehicle turrets: a tree of them travels with the body and the game's turret (parents first
/// whatever the order written; a missing parent, a loop or a reserved id left out), each drawn
/// at its layer; one that aims turns at its rate inside its arc to a target it can take, and a
/// machine gun fires bursts within its cone while the gunner is in, each round sent as
/// turret_fired, landing after its flight as the game's hit with the gun's damage; ammo runs
/// out; QM.Vehicles.aim gives a target; an ordnance gun launches its round; a variant's turrets
/// take the vehicle's place; qm.toml files through QM.Data.
#[test]
fn vehicle_turrets() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "vehicles_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
local drawn = {}
local function image(name, w, h) return { name = name, getWidth = function() return w end, getHeight = function() return h end } end
love = { timer = { getTime = function() return 0 end },
  graphics = { draw = function(img, x, y, a, sx, sy, ox, oy)
    drawn[#drawn + 1] = { name = img.name, x = x, y = y, a = a, layer = drawing }
  end } }
cupola, mg, bow, muzzleFlash1 = image("cupola", 20, 20), image("mg", 6, 20), image("bow", 10, 10), image("flash", 16, 20)
local hits, misses, sounds = {}, {}, 0
function soldierHit2(vi, ti) hits[#hits + 1] = { vi = vi, ti = ti, bonus = player.deployedVehicles[vi].damageBonus } end
function soldierMissed2(vi, ti) misses[#misses + 1] = { vi = vi, ti = ti } end
function addParticle(p, kind, x, y, r) p.sprite = kind == "muzzleFlash" and "muzzleFlash1" or "shell" p.velocity = 0 p.x, p.y = x, y end
coax1 = { clone = function() sounds = sounds + 1 return { setPitch = function() end, setVolume = function() end, play = function() end } end }
for i = 2, 8 do _G["coax" .. i] = coax1 end
player = { deployedVehicles = {}, deployedTroops = {}, particles = {}, topParticles = {}, gameType = 0 }
function standarize() end
function delayUpdate(dt) end
--RUNTIMES--
local V = QM.Vehicles
local function near(a, b) return math.abs(a - b) < 1e-6 end
local tank = { tag = "sherman", faction = "allied", x = 100, y = 200, rotation = 0, turret = 1,
  turretCurrentAngle = math.pi / 2, secondTurret = 0, gunner = 1, skill = 50, damageBonus = 10, noFireTimer = 0, health = 100 }
player.deployedVehicles[1] = tank

-- The tree: written child first, a gun on the commander's cupola on the game's turret.
V.set("sherman", { turrets = {
  { id = "cmdr_mg", parent = "cmdr", image = "mg", offset = { 0, 5 } },
  { id = "cmdr", parent = "turret", image = "cupola", offset = { 10, 0 } },
  { id = "bow", image = "bow", offset = { 0, 30 }, aims = "target", arc = { -45, 45 }, turn_rate = 90,
    range = 500, targets = "soldiers",
    gun = { damage = 200, burst = { 2, 2 }, interval = 0.1, reload = 1, ammo = 3, cone = 10 } },
  { id = "lost", parent = "nowhere", image = "mg" },
  { id = "a", parent = "b" }, { id = "b", parent = "a" },
  { id = "body", image = "mg" },
} })
local list = V.get("sherman").turrets
check(#list == 3 and list[1].id == "cmdr" and list[2].id == "bow" and list[3].id == "cmdr_mg",
  "parents first; a missing parent, a loop and the id body left out")
check(list[1].layer == "above_turret" and list[3].layer == "above_turret" and list[2].layer == "above_body",
  "a turret's layer: the game turret's, the body's, its parent's")
local by = {}
for _, t in ipairs(V.turrets(tank)) do by[t.id] = t end
check(near(by.cmdr.x, 100) and near(by.cmdr.y, 210) and near(by.cmdr.angle, math.pi / 2), "on the game's turret, turned with it")
check(near(by.cmdr_mg.x, 95) and near(by.cmdr_mg.y, 210) and near(by.cmdr_mg.angle, math.pi / 2), "on the cupola, turned with it")
check(near(by.bow.x, 100) and near(by.bow.y, 230), "on the body")
tank.turretCurrentAngle = 0
for _, t in ipairs(V.turrets(tank)) do by[t.id] = t end
check(near(by.cmdr_mg.x, 110) and near(by.cmdr_mg.y, 205), "the game's turret turns: the cupola and its gun go with it")

drawn = {}
drawing = "above_body" __qm_veh_parts(tank, "above_body")
drawing = "above_turret" __qm_veh_parts(tank, "above_turret")
check(#drawn == 3 and drawn[1].name == "bow" and drawn[1].layer == "above_body" and drawn[2].name == "cupola"
  and drawn[3].name == "mg" and drawn[3].layer == "above_turret", "each drawn at its layer, parents first")

-- Aiming: an enemy behind is outside the arc; one ahead and to the side is turned to.
local friend = { x = 100, y = 260, faction = "allied", health = 100, dead = 0 }
local behind = { x = 100, y = 0, faction = "axis", health = 100, dead = 0 }
player.deployedTroops = { friend, behind }
V.tick(0.2)
check(V.turrets(tank)[2].target == nil, "nothing in its arc")
local ahead = { x = 250, y = 430, faction = "axis", health = 100, dead = 0 }
player.deployedTroops[3] = ahead
local fired = {}
QM.Events.on("turret_fired", function(v, id, u) fired[#fired + 1] = { v = v, id = id, u = u } end)
V.tick(0.2)
local bowt = V.turrets(tank)[2]
check(bowt.target == ahead and near(bowt.angle, -math.rad(18)), "turns toward it at its rate")
check(#fired == 0, "holds fire until within its cone")
V.tick(0.2)
check(#fired == 1 and fired[1].v == tank and fired[1].id == "bow" and fired[1].u == ahead, "fires once in its cone: turret_fired")
check(sounds == 1 and #player.topParticles == 1 and #player.particles == 1 and tank.flagged == 15, "heard, a flash and a case, shown on the map")
V.tick(0.05)
check(#fired == 1, "the next round after the interval")
V.tick(0.06)
check(#fired == 2, "the burst's second round")
check(#hits == 0, "rounds still on their way")
V.tick(0.2) V.tick(0.2)
check(#hits == 2 and hits[1].vi == 1 and hits[1].ti == 3 and near(hits[1].bonus, 120) and tank.damageBonus == 10,
  "they land as the game's hit, its damage doubled, the bonus put back")
V.tick(0.25)
check(#fired == 2, "a reload between bursts")
V.tick(0.25) V.tick(0.25)
check(#fired == 3, "the next burst")
for i = 1, 10 do V.tick(0.25) end
check(#fired == 3, "out of ammunition")

-- No gunner, no fire; an order picks the target.
V.set("sherman", { turrets = { { id = "pintle", parent = "turret", aims = "target", gun = { burst = { 1, 1 }, reload = 0.5 } } } })
local near_one = { x = 100, y = 300, faction = "axis", health = 100, dead = 0 }
player.deployedTroops = { near_one, ahead }
tank.gunner = 0
fired = {}
V.tick(0.1)
check(#fired == 0, "holds fire while the gunner is out")
tank.gunner = 1
check(V.aim(tank, "pintle", ahead) and not V.aim(tank, "none", ahead), "aim: a turret the vehicle has")
for i = 1, 20 do V.tick(0.1) end
check(#fired > 0 and fired[1].u == ahead, "fires at the target it was given")
V.aim(tank, "pintle", nil)
for i = 1, 20 do V.tick(0.1) end
check(V.turrets(tank)[1].target == near_one, "with no order, the nearest")
QM.AI = { orders = { [tank] = { target = ahead } } }
for i = 1, 20 do V.tick(0.1) end
check(V.turrets(tank)[1].target == ahead, "one QM.AI ordered the vehicle to fire at")
QM.AI = nil

-- A gun on a turret that aims: its range and targets handed down, its parent's target taken.
V.set("sherman", { turrets = {
  { id = "ring", parent = "turret", aims = "target", range = 900, targets = "soldiers" },
  { id = "ring_mg", parent = "ring", gun = { burst = { 1, 1 }, reload = 0.2 } },
  { id = "own", parent = "ring", range = 300, targets = "any" },
} })
local rl = V.get("sherman").turrets
check(rl[2].range == 900 and rl[2].targets == "soldiers" and rl[3].range == 300 and rl[3].targets == "any",
  "range and targets: the parent turret's unless set")
tank.turretCurrentAngle = 0
local far = { x = 100, y = -600, faction = "axis", health = 100, dead = 0 }
local nearer = { x = 130, y = 0, faction = "axis", health = 100, dead = 0 }
player.deployedTroops = { nearer, far }
V.aim(tank, "ring", far)
fired = {}
for i = 1, 20 do V.tick(0.1) end
local rmg = {}
for _, f in ipairs(fired) do if f.id == "ring_mg" then rmg[#rmg + 1] = f end end
check(#rmg > 0 and rmg[#rmg].u == far, "the gun fires at what its turret turned to, past the default range")

-- An ordnance gun: its round launched from the muzzle.
local launched = {}
QM.Ordnance = { find = function(id, mod) if id == "rocket" and mod == "example_mod" then return { kind = "thrown" } end end,
  launch = function(from, g, x, y, lock) launched[#launched + 1] = { from = from, lock = lock } return {} end }
V.load("example_mod", { sherman = { turrets = { { id = "pod", gun = { fires = "rocket", muzzle = { 0, 10 } } } } } })
check(V.get("sherman").turrets[1].gun.reload == 4 and V.get("sherman").turrets[1].gun.burst[2] == 1, "an ordnance gun's defaults")
player.deployedTroops = { { x = 100, y = 300, faction = "axis", health = 100, dead = 0 } }
fired = {}
V.tick(0.1)
check(#launched == 1 and near(launched[1].from.y, 210) and launched[1].from.qmVehicle == tank and #fired == 1,
  "launched from the muzzle, sent as turret_fired")

-- A variant's turrets in place of its vehicle's; {} takes them away.
V.variant("sherman", "bare", { turrets = {} })
local v2 = { tag = "sherman", faction = "allied", x = 0, y = 0, rotation = 0, qmVariant = "bare" }
check(#V.turrets(v2) == 0, "a variant's {} takes them away")

-- qm.toml: a file through QM.Data.
QM.Data.image = function(path) if path == "C:/m/cupola.png" then return cupola end end
V.load("example_mod", { m20 = { turrets = { { id = "ring", image_file = "C:/m/cupola.png" }, { id = "gone", image_file = "C:/m/gone.png" } } } })
local m20 = V.get("m20").turrets
check(#m20 == 2 and m20[1].image == cupola and m20[2].image == nil, "a qm.toml file; one missing drawn without it")
check(V.tick_wrapped, "the frame hook is in")

-- A crewman in the hatch while the gunner is in; the closed lid while he is out.
V.set("sherman", { turrets = {
  { id = "hatch", parent = "turret", image = "cupola" },
  { id = "crew", parent = "hatch", image = "mg", when = "manned" },
  { id = "lid", parent = "hatch", image = "bow", when = "unmanned" },
  { id = "odd", parent = "hatch", image = "bow", when = "sometimes" },
} })
check(V.get("sherman").turrets[4].when == "always", "an unknown when: always")
tank.gunner = 1
drawn = {}
drawing = "above_turret" __qm_veh_parts(tank, "above_turret")
check(#drawn == 3 and drawn[2].name == "mg", "manned: the crewman, not the lid")
tank.gunner = 0
drawn = {}
__qm_veh_parts(tank, "above_turret")
check(#drawn == 3 and drawn[2].name == "bow" and drawn[3].name == "bow", "unmanned: the lid, not the crewman")
done()
"#,
    );
}

/// QM.Debrief: handlers' lines in order (a string, a list, nil), an erroring handler logged and
/// skipped, asked once while a screen stays open, capped per screen, drawn outlined in the
/// game's fade, with the battle's reason from battle_won.
#[test]
fn debrief_lines() {
    run(
        &["events_runtime.lua", "debrief_runtime.lua"],
        r#"
local clock = 0
local printed, font = {}, "game"
love = {
  timer = { getTime = function() return clock end },
  graphics = {
    getFont = function() return font end,
    setFont = function(f) font = f end,
    printf = function(t, x, y, w, align) printed[#printed + 1] = { text = t[2], col = t[1], x = x, y = y, font = font } end,
  },
}
cardFont, tpFont, nonoFont, uiFade = "card", "tp", "nono", 102
--RUNTIMES--
local D = QM.Debrief
check(D ~= nil and type(__qm_debrief_draw) == "function", "loaded")
__qm_debrief_draw("won")
check(#printed == 0, "nothing without handlers")
check(#QM.Events.handlers == 0, "no listeners until a mod adds a handler")
local asked = 0
local seen
D.add("a", function(r) asked = asked + 1 seen = r return "HEARTS AND MINDS: STEADY" end)
D.add("b", function(r) return { "ROE: 0 CIVILIANS HIT", 5, {}, "" } end)
local bad = D.add("c", function() error("boom") end)
D.add("d", function() return nil end)
D.add("e", function() return { "4", "5" } end)
check(#QM.Events.handlers == 3, "battle_won, battle_lost and battle_start once")
local l = D.lines({ won = true })
check(#l == 5 and l[1] == "HEARTS AND MINDS: STEADY" and l[3] == "5" and l[5] == "5", "in order, strings and numbers only")
check(D.add("x", "not a function") == nil, "add needs a function")
QM.Events.emit("battle_won", "advanced")
asked = 0
__qm_debrief_draw("won")
check(asked == 1 and seen.won == true and seen.how == "advanced", "asked as the screen opens, with the result")
check(#printed == 15, "three lines, each outlined: " .. #printed)
check(printed[5].text == "HEARTS AND MINDS: STEADY" and printed[5].col[1] == 1 and math.abs(printed[5].col[4] - 0.4) < 1e-9, "white, in the game's fade")
check(printed[1].col[1] == 0 and printed[1].font == "card" and printed[5].y == 86 and printed[10].y == 108, "outline, font, rows")
check(font == "game", "the font put back")
clock = 0.1
__qm_debrief_draw("won")
check(asked == 1, "not asked again while the screen stays open")
clock = 2
printed = {}
D.remove(bad)
QM.Events.emit("battle_lost", "squad_lost")
__qm_debrief_draw("lost")
check(asked == 2 and seen.won == false and seen.how == "squad_lost", "a new screen asks again")
check(#printed == 20 and printed[5].y == 470 and printed[5].font == "tp", "four lines on the lost screen")
check(D.remove(bad) == false, "removed once")

-- Classic's end screen and Trench mode's: their places, the mode as the battle began, and
-- Trench mode's screen (also its menu) only after a battle.
clock = 4
printed = {}
QM.Mode = { name = function() return player_mode end }
player_mode = "rush"
QM.Events.emit("battle_start")
player_mode = "campaign"   -- the game's end of a Classic game goes back to the Campaign's profile
QM.Events.emit("battle_lost", "overrun")
__qm_debrief_draw("classic")
check(seen.screen == "classic" and seen.won == false and seen.how == "overrun", "Classic's end screen")
check(seen.mode == "rush", "the mode the battle began in: " .. tostring(seen.mode))
check(#printed == 10 and printed[5].y == 640 and printed[10].y == 657 and printed[5].font == "nono", "two lines under its stats")
clock = 6
printed = {}
QM.Events.emit("battle_start")
__qm_debrief_draw("trench")
check(#printed == 0, "Trench mode's screen before a battle ends: nothing")
QM.Events.emit("battle_won", "held")
__qm_debrief_draw("trench")
check(seen.screen == "trench" and seen.won == true and seen.how == "held", "the line held: won")
check(#printed == 15 and printed[5].y == 448 and printed[5].x == 739 and printed[5].font == "nono", "three lines under Trench mode's summary button")
check(printed[5].col[4] == 1, "whole: that screen has no uiFade")
done()
"#,
    );
}

/// Held launchers: drawn only in a frame with a hold point, at it, turned with the soldier, at
/// the frame file's pixel density; which launcher by state and counters; the player's own shots;
/// a faction's own launchers; a variant's hold points; the _over frame; nothing without one.
#[test]
fn held_launchers() {
    run(
        &["events_runtime.lua", "where_runtime.lua", "art_runtime.lua"],
        r#"
math.randomseed(3)
local drawn = {}
love = { math = { random = function() return math.random() end },
  graphics = { draw = function(img, x, y, r, sx, sy, ox, oy)
    drawn[#drawn + 1] = { img = img, x = x, y = y, r = r, sx = sx, sy = sy, ox = ox, oy = oy }
  end } }
local function img(name, w, h, k)
  return setmetatable({ name = name, rw = w, rh = h, k = k }, { __index = {
    getWidth = function(self) return self.rw * (self.k or 1) end,
    getHeight = function(self) return self.rh * (self.k or 1) end } })
end
QM = { Sprites = { rawSize = function(i) return i.rw, i.rh end,
  scaleOf = function(i) return i.k or 1, i.k or 1 end } }
__qm_wrap = function(name, make) _G[name] = make(_G[name]) end
zooking2 = function(dude) end
zooking4 = function(dude) dude.fliegerfaust = -1 end
allied_bazooka1, allied_bazooka2, allied_faustFired = img("b1", 80, 60), img("b2", 80, 60), img("ff", 80, 60)
allied_bazooka, allied_bazookaFired, allied_idle = img("zook", 80, 60), img("zookF", 80, 60), img("idle", 80, 60)
allied_bazooka1_over = img("b1 over", 80, 60)
axis_bazooka1 = img("axis b1", 80, 60)
local rpg, rpgFired, flieger, at4, red = img("rpg", 40, 10), img("rpg fired", 40, 10), img("flieger", 30, 8), img("at4", 50, 8), img("red faust", 30, 8)
player = { gameType = 1, gainz = 1 }
--RUNTIMES--
local A = QM.Art
local function near(a, b) return math.abs(a - b) < 1e-6 end
local s = { tag = "allied", faction = "allied", spec = "rifle", x = 100, y = 200, rotation = 0, state = "bazooka1", qmArt = false }

__qm_held(s, 0)
check(#drawn == 0, "no launchers: nothing")
A.launcher("faust", { image = rpg, fired = rpgFired, grip = { 10, 4 } })
__qm_held(s, 0)
check(#drawn == 0, "no hold point: the frame is drawn as it is")

A.hold("allied", { bazooka1 = { 60, 50 }, bazooka2 = { 60, 50, 90 }, faustFired = false })
drawn = {}
__qm_held(s, 0)
local d = drawn[1]
check(d and d.img == rpg and near(d.x, 110) and near(d.y, 210) and near(d.r, 0), "at the hold point: " .. tostring(d and d.x) .. "," .. tostring(d and d.y))
check(d and near(d.sx, 0.5) and near(d.ox, 10) and near(d.oy, 4), "at the frame's density, by its grip")
check(drawn[2] and drawn[2].img == allied_bazooka1_over and near(drawn[2].ox, 40) and near(drawn[2].oy, 30), "then the _over frame")

-- Turned with him; his shadow's launcher, with no _over.
s.rotation = math.pi / 2
drawn = {}
__qm_held(s, 2)
d = drawn[1]
check(#drawn == 1 and near(d.x, 92) and near(d.y, 212) and near(d.r, math.pi / 2), "the shadow's, turned: " .. d.x .. "," .. d.y)
s.rotation = 0

-- The counters pick the launcher; one with no entry is the faust; kept after the shot.
s.fliegerfaust = 1
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == rpg and s.qmFaust == "fliegerfaust", "no fliegerfaust entry: the faust's")
A.launcher("fliegerfaust", { image = flieger })
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == flieger, "the fliegerfaust")
s.state, s.fliegerfaust = "bazooka2", 0
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == flieger and near(drawn[1].r, math.rad(90)), "kept after the shot, turned by the hold's turn")
s.state = "idle"
drawn = {}
__qm_held(s, 0)
check(#drawn == 0 and s.qmFaust == nil, "another state: none, and forgotten")
s.state = "bazooka2"
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == rpgFired, "bazooka2 with no aim before: the faust, fired")

-- The player's own shots: faustFired, held false here.
s.state = "faustFired"
zooking4(s)
drawn = {}
__qm_held(s, 0)
check(s.qmFaust == "fliegerfaust" and #drawn == 0, "his own fliegerfaust; a false hold point draws nothing")
A.hold("allied", { faustFired = { 60, 50 } })
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == flieger, "the fliegerfaust he fired")
zooking2(s)
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == rpgFired, "the faust from loot, fired")

-- The bazooka frames: the launcher round armed, else the bazooka; none of either, nothing.
s.state, s.qmHeld = "bazooka", "red_army:at4_shot"
A.hold("allied", { bazooka = { 50, 40 } })
drawn = {}
__qm_held(s, 0)
check(#drawn == 0, "no bazooka or round entry: nothing")
A.launcher("red_army:at4_shot", { image = at4 })
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == at4 and s.qmFaust == nil, "the round's launcher")

-- A faction's own launchers, in its own soldiers' frames only.
A.launcher("faust", { image = red, owner = "red_army" })
A.hold("axis", { bazooka1 = { 40, 30 } }, "red_army")
local g = { tag = "axis", faction = "axis", x = 0, y = 0, rotation = 0, state = "bazooka1" }
drawn = {}
__qm_held(g, 0)
check(drawn[1].img == red, "the faction's own faust")
s.state, s.qmHeld = "bazooka1", nil
drawn = {}
__qm_held(s, 0)
check(drawn[1].img == rpg, "the other side's soldiers keep theirs")

-- A variant: its own hold points, else its unit's (it shares his canvas). 2x art: the
-- launcher is drawn at the frame file's density.
local desertB1 = img("desert b1", 160, 120, 0.5)
local art = A.variant("allied", "desert", { images = { bazooka1 = desertB1 }, hold = { bazooka1 = { 120, 100 } } })
local v = { tag = "allied", faction = "allied", spec = "rifle", x = 100, y = 200, rotation = 0, state = "bazooka1", qmArt = art }
drawn = {}
__qm_held(v, 0)
d = drawn[1]
check(d and near(d.x, 110) and near(d.y, 210) and near(d.sx, 0.25), "2x art: the same spot, at its density")
check(#drawn == 1, "the variant has no _over of its own")
local art2 = A.variant("allied", "snow", { images = { idle = img("snow idle", 80, 60) } })
v.qmArt = art2
drawn = {}
__qm_held(v, 0)
check(drawn[1] and near(drawn[1].x, 110), "a variant without the frame: the unit's frame and hold point")

-- A frame placed inside its box (own_size, a [sprites] rule): its box is 80x60 and it is drawn at
-- its own 160x120, 10 to the right, so the launcher and the _over frame go with it.
local place = { draw_size = { 160, 120 }, offset = { -30, -30 }, rotate = 0 }
QM.Sprites.transformOf = function(i) return i == desertB1 and place or nil end
v.qmArt = art
_G[art .. "_bazooka1_over"] = img("desert over", 160, 120)
drawn = {}
__qm_held(v, 0)
d = drawn[1]
check(near(d.x, 125) and near(d.y, 220) and near(d.sx, 0.5), "own size: " .. d.x .. "," .. d.y .. " at " .. d.sx)
check(near(drawn[2].x, 105) and near(drawn[2].y, 200) and near(drawn[2].sx, 0.5), "and its _over frame")
place = { offset = { 0, 0 }, rotate = 90, flip = "x" }
drawn = {}
__qm_held(v, 0)
d = drawn[1]
check(near(d.x, 90) and near(d.y, 190) and near(d.r, math.pi / 2) and near(d.sx, -0.25) and near(d.sy, 0.25),
  "mirrored, then turned: " .. d.x .. "," .. d.y)
done()
"#,
    );
}

/// A faction's [launchers] and hold points go to QM.Art as its own: its units', its variants'
/// and its class looks'.
#[test]
fn faction_held_launchers() {
    run(
        &[
            "events_runtime.lua",
            "where_runtime.lua",
            "art_runtime.lua",
            "faction_runtime.lua",
        ],
        r#"
love = { filesystem = { newFileData = function(bytes, name) return { name = name } end },
  graphics = { newImage = function(fd) return { fd.name } end },
  math = { random = function() return math.random() end } }
--RUNTIMES--
local p = os.tmpname()
local f = io.open(p, "wb") f:write("png") f:close()
local dir, file = p:match("^(.*)[/\\]([^/\\]+)$")
local R = __qm_factions_runtime
R.load_unit_art({ id = "red", root = dir, replaces = "allied",
  launchers = { faust = { image = file, grip = { 3, 2 } }, ["red:at4_shot"] = { image = file, fired = file } },
  holds = { allied = { bazooka1 = { 40, 30, 0 }, faustFired = false }, sarge = { bazooka1 = { 40, 30, 0 } } },
  unit_art = { { unit = "base", tags = { "allied", "sarge" }, variants = { { id = "desert", frames = { idle = file }, hold = { bazooka1 = { 41, 30, 0 } } } } } },
  class_looks = { medic = { idle = file } }, class_look_holds = { medic = { bazooka1 = { 39, 30, 0 } } } })
os.remove(p)
local A = QM.Art
check(A.owned.red and A.owned.red.faust and A.owned.red.faust.grip.x == 3, "the faction's faust, with its grip")
check(A.owned.red["red:at4_shot"] and A.launchers.faust == nil, "its round's launcher; none set for everyone")
check(A.holds.allied._bazooka1.x == 40 and A.holds.allied._faustFired == false and A.holdOwner.allied == "red", "the unit's hold points, the faction's")
check(A.holds["qmart:red:base:desert"]._bazooka1.x == 41 and A.holdOwner["qmart:red:base:desert"] == "red", "the variant's")
check(A.holds["qmlook:red:medic"]._bazooka1.x == 39 and A.holdOwner["qmlook:red:medic"] == "red", "the class look's")
check(R.summary({ launchers = { faust = {} } }):find("1 held launchers") ~= nil, "in the summary")
done()
"#,
    );
}

#[test]
fn structures() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "map_runtime.lua",
            "structures_runtime.lua",
        ],
        r#"
-- The game's code, as far as these checks need it.
local roll = 55
function randNbr(n) return roll end
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x1 - x2) ^ 2 + (y1 - y2) ^ 2) end
function distanceCheck2(a, b) return distanceCheck(a.x, a.y, b.x, b.y) end
function insideBunker2(x, y)
  for _, g in ipairs(player.groundType) do
    if g.radius == 0 and g.width ~= 0 and g.name == "concrete" and g.cover > 40 and x > g.x and x < g.x + g.width and y > g.y and y < g.y + g.length then return true end
  end
  return false
end
function insideBuilding2(x, y)
  for _, g in ipairs(player.groundType) do
    if g.radius == 0 and g.width ~= 0 and g.name == "wood" and g.width ~= 89 and x > g.x and x < g.x + g.width and y > g.y and y < g.y + g.length then return g.cheeseID end
  end
  return -1
end
-- los's building count: two switches between outside and inside block the line.
function los(x1, x2, y1, y2)
  local d = distanceCheck(x1, y1, x2, y2)
  local n = math.floor(d / 10)
  local inside = (insideBunker2(x1, y1) or insideBuilding2(x1, y1) > 0) and 1 or 0
  local switches = 0
  for i = 0, n do
    local x, y = x1 + (x2 - x1) * i / math.max(n, 1), y1 + (y2 - y1) * i / math.max(n, 1)
    local now = (insideBunker2(x, y) or insideBuilding2(x, y) > 0) and 1 or 0
    if now ~= inside then switches = switches + 1 inside = now end
    if switches >= 2 then return false end
  end
  return true
end
function los2(a, b) return los(a.x, b.x, a.y, b.y) end
function los3(a, b) return los(a.x, b.x, a.y, b.y) end
function oppositeOfCover(dude, shooter, cover)
  if cover.midpoint < dude.x then return shooter.x < cover.midpoint end
  return shooter.x > cover.midpoint
end
rolls = 0
function savedByCover(dude, shooter)
  rolls = rolls + 1
  last_pen = shooter.penetration
  for _, g in ipairs(player.groundType) do
    if g.cover > 0 then
      if g.radius ~= 0 then
        if distanceCheck2(dude, g) < g.radius then return randNbr(100) < g.cover - shooter.penetration end
      elseif g.width ~= 0 and dude.x > g.x and dude.x < g.x + g.width and dude.y > g.y and dude.y < g.y + g.length then
        if g.midpoint ~= 0 then
          if oppositeOfCover(dude, shooter, g) then return randNbr(100) < g.cover - shooter.penetration end
        else
          return randNbr(100) < g.cover - shooter.penetration
        end
      end
    end
  end
  return false
end
function deleteRelatedCover(id)
  for i = #player.groundType, 1, -1 do if player.groundType[i].cheeseID == id then table.remove(player.groundType, i) end end
end
function fortify(x, y)
  for _, b in ipairs(player.buildings) do
    if distanceCheck(b.x, b.y, x, y) < 200 then
      b.fortified = 1
      for _, g in ipairs(player.groundType) do if g.cheeseID == b.cheeseID then g.cover = 75 end end
      return
    end
  end
end
function destruction(x, y, r)
  for i = #player.buildings, 1, -1 do
    local b = player.buildings[i]
    if distanceCheck(b.x, b.y, x, y) < r then
      deleteRelatedCover(b.cheeseID)
      player.deco[#player.deco + 1] = { name = b.name .. "_destroyed", x = b.x, y = b.y, size = 10, rotation = b.rotation }
      table.remove(player.buildings, i)
    end
  end
end
local function floor(id, x, y, w, l, name, cover) return { name = name or "wood", x = x, y = y, width = w, length = l, radius = 0, cover = cover or 50, midpoint = 0, cheeseID = id } end
-- A church at 1000, 500 (its floor 700..1300 by 400..600), another turned a quarter at 3000, 500.
player = { gameState = 1, buildings = {
    { name = "church", x = 1000, y = 500, rotation = 0, cheeseID = 7, fortified = 0, fortifiable = "yes" },
    { name = "church", x = 3000, y = 500, rotation = math.pi / 2, cheeseID = 8, fortified = 0 } },
  placeables = { { name = "sandBags", x = 2000, y = 2000, size = 20, rotation = 0, cheeseID = 9 } },
  deco = { { name = "ruins1", x = 5000, y = 500, size = 10, rotation = 0 } }, rocks = {},
  groundType = { floor(7, 700, 400, 600, 200), floor(8, 2900, 200, 200, 600),
    -- An area a save kept from a profile that is gone.
    { name = "dirt", x = 0, y = 0, width = 10, length = 10, radius = 0, cover = 30, midpoint = 0, qmStructure = "gone" } } }
local game = { los = los, los2 = los2, los3 = los3, savedByCover = savedByCover, fortify = fortify }
--RUNTIMES--
local S, E = QM.Structures, QM.Events

-- No profile: nothing of the game's is wrapped, and the saved area of a gone profile goes.
player.gameState = 0
E.tick()
for name, fn in pairs(game) do check(_G[name] == fn, name .. " untouched") end
check(#player.groundType == 2, "the gone profile's area is taken out")
player.gameState = 1
E.tick()

-- The church's profile, as structures.toml hands it over.
QM.Data.apply("example_mod", { structures = {
  church = {
    floor_cover = { standing = 40, fortified = 70 },
    zones = {
      { kind = "wall", line = { { -300, -100 }, { -50, -100 } }, thickness = 10, name = "north west" },
      -- Cover under the window, where a soldier stands; the window itself gives none.
      { line = { { -50, -85 }, { 50, -85 } }, thickness = 20, cover = 60, facing = "out" },
      { kind = "window", line = { { -50, -100 }, { 50, -100 } } },
      { kind = "wall", line = { { 50, -100 }, { 300, -100 } }, thickness = 10 },
      { kind = "window", line = { { -50, 100 }, { 50, 100 } } },
      { kind = "door", line = { { 100, 100 }, { 150, 100 } } },
      { kind = "closed_door", line = { { -150, 100 }, { -100, 100 } } },
      { cover = 70, resist = 20, box = { 200, 0, 260, 60 } },
      { cover = 30, box = { -200, 0, -150, 50 }, when = "standing" },
      { cover = 90, box = { -200, 0, -150, 50 }, when = "fortified" },
      { cover = 20, circle = { 0, 0, 100 }, when = "destroyed" },
    } },
  sandBags = { zones = { { cover = 45, box = { -10, -10, 10, 10 } },
    -- An obstacle gives no cover; a cover zone told to block is ground to stand on all the same.
    { kind = "obstacle", cover = 50, box = { -10, -40, 10, -20 } },
    { kind = "cover", move = false, sight = false, cover = 50, box = { -10, 20, 10, 40 } } } },
  -- A slanted strip: its upright box is far bigger than the strip.
  bunker1 = { zones = { { line = { { -100, -100 }, { 100, 100 } }, thickness = 20, cover = 80 } } },
  ruins1 = { zones = { { kind = "cover", cover = 40, box = { -60, -60, 60, 60 } } } },
  ["example_mod:art/house.png"] = { zones = { { kind = "wall", box = { -5, -5, 5, 5 } } } },
} })
check(S.profile("church") ~= nil and S.owners.church == "example_mod", "loaded from the data")
check(table.concat(S.keys("example_mod"), ",") == "bunker1,church,example_mod:art/house.png,ruins1,sandBags", "a mod's keys, sorted")
check(#S.keys("other_mod") == 0 and #S.keys() == 5, "another mod's none; all of them")
player.gameState = 0
E.tick()
check(los ~= game.los and los2 ~= game.los2 and los3 ~= game.los3 and savedByCover ~= game.savedByCover, "wrapped once profiles need it")
local changes = S.changed()
check(changes >= 1, "rebuilt")

-- Sight: the wall blocks, the window doesn't, and through both windows the building no longer
-- counts as solid (its floor is out of the game's count).
check(los(800, 800, 300, 450) == false, "blocked by the north west wall")
check(los(1000, 1000, 300, 450) == true, "through the north window")
check(game.los(1000, 1000, 300, 700) == false, "the game alone: two switches")
check(los(1000, 1000, 300, 700) == true, "through both windows")
check(los(875, 875, 300, 700) == false, "through the north window and the closed door: blocked")
check(los(1125, 1125, 300, 700) == false, "the north wall blocks before the door")
check(los(800, 800, 400, 450) == true, "a soldier at the wall sees past it")
check(player.groundType[1].name == "dirt", "the floor is the game's again after the call")
for _, g in ipairs(player.groundType) do check(g.name == "wood" or g.name == "dirt", "floors given back: " .. tostring(g.name)) end
check(los2({ x = 3000, y = 300 }, { x = 3200, y = 300 }) == false, "the turned church's wall")
check(los2({ x = 3000, y = 900 }, { x = 3200, y = 900 }) == true, "past the turned church")
for _, g in ipairs(player.groundType) do check(g.name == "wood" or g.name == "dirt", "floors given back after a nested call: " .. tostring(g.name)) end

-- Movement is only answered.
check(S.crosses(1000, 300, 1000, 450, "move") ~= nil, "a window stops movement")
local w, hx, hy = S.crosses(1125, 650, 1125, 550, "move")
check(w == nil, "through the door")
local wall, x, y = S.crosses(800, 300, 800, 450, "sight")
check(wall and wall.name == "north west" and math.abs(y - 395) < 0.01, "where the line meets the wall: " .. tostring(y))

-- Cover: the profile's areas ahead of the floor, in zone order, tied to the church.
local first = player.groundType[1]
check(first.qmStructure == "church" and first.cover == 59.99 and first.cheeseID == 7, "the window's cover first")
local fl
for _, g in ipairs(player.groundType) do if g.cheeseID == 7 and g.name == "wood" then fl = g end end
check(fl and fl.cover == 40, "floor_cover standing: " .. tostring(fl and fl.cover))

-- The roll: a shooter outside is held off by the cover under the window, one inside isn't.
local dude = { x = 1000, y = 415 }
check(savedByCover(dude, { x = 1000, y = 100, penetration = 0 }) == true, "covered from outside")
check(savedByCover(dude, { x = 1000, y = 550, penetration = 0 }) == false, "not from inside (the floor's 40 decides)")
check(first.cover == 59.99, "the window's cover put back")
-- No area is one of the grounds the game knows by its cover value, nor one its engineers blow up
-- that wasn't; the roll is the same.
do
  local keep = player
  player = { gameState = 1, buildings = {}, deco = {}, rocks = {}, groundType = {},
    placeables = { { name = "barrel", x = 0, y = 0, size = 10, rotation = 0, cheeseID = 31 } } }
  for _, v in ipairs({ 40, 44, 45, 47, 51, 60, 65, 75, 76 }) do
    S.define("barrel", { zones = { { cover = v, circle = { 0, 0, 40 } } } })
    S.rebuild()
    local c = player.groundType[1].cover
    check((c ~= v or v == 44) and (v > 40 and v < 75 and v ~= 44) == (c > 40 and c < 75 and c ~= 44), "cover " .. v .. ": " .. c)
    for n = 1, 100 do if n ~= 75 then check((n < c) == (n < v), "the roll at " .. n .. " of " .. v) end end
  end
  S.define("barrel", nil)
  player = keep
  S.rebuild()
end

-- Cover is only where a soldier stands: an obstacle gives none, and a cover zone keeps its
-- cover and lets sight and movement pass whatever it says.
local bags = S.zones({ key = "sandBags" })
check(#bags == 3 and bags[2].cover == 0 and bags[2].move == false and bags[2].sight == true, "an obstacle gives no cover")
check(bags[3].cover == 50 and bags[3].move == true and bags[3].sight == true, "a cover zone always passes")
check(#S.zones({ key = "sandBags", cover = true }) == 2, "two cover areas for the sandbags")

-- The slanted strip: inside it, covered; inside its upright box but off the strip, not.
player.placeables[#player.placeables + 1] = { name = "bunker1", x = 6000, y = 2000, size = 10, rotation = 0, cheeseID = 12 }
S.rebuild()
check(savedByCover({ x = 6050, y = 2050 }, { x = 5000, y = 2000, penetration = 0 }) == true, "on the strip")
check(savedByCover({ x = 6080, y = 1920 }, { x = 5000, y = 2000, penetration = 0 }) == false, "in its box, off the strip")
for _, g in ipairs(player.groundType) do check(g.cover ~= 0, "every area's cover put back") end
table.remove(player.placeables)
S.rebuild()
-- Resist: penetration 20 would leave 50; resist 20 makes it 70.
local shooter = { x = 900, y = 530, penetration = 20 }
local n = rolls
check(savedByCover({ x = 1230, y = 530 }, shooter) == true, "resist keeps the cover")
check(rolls == n + 1 and shooter.penetration == 20, "the game's roll ran and penetration is back")
-- Resist takes penetration down to none, no further.
savedByCover({ x = 1230, y = 530 }, { x = 900, y = 530, penetration = 5 })
check(last_pen == 0, "penetration 5 less resist 20 is 0: " .. tostring(last_pen))

-- A resized placeable and a ruin.
local sb = S.zones({ key = "sandBags" })[1]
check(sb and sb.minx == 1980 and sb.maxx == 2020, "sandbags at size 20: " .. tostring(sb and sb.minx))
check(#S.at(5000, 500) == 1 and S.at(5000, 500)[1].key == "ruins1", "the ruin's cover")

-- Fortified: the game raises the floors to 75, the profile says 70, and the fortified zones hold.
fortify(1000, 500)
S.refresh()
check(fl.cover == 70, "floor_cover fortified: " .. tostring(fl.cover))
local covers = {}
for _, z in ipairs(S.at(825, 525)) do covers[#covers + 1] = z.cover end
check(#covers == 1 and covers[1] == 90, "the fortified zone: " .. table.concat(covers, ","))
-- A floor the profile has at 75 already, with nothing said of a fortified one: the game's 75 then,
-- not the floor's own cover from before.
do
  local keep = player
  player = { gameState = 1, placeables = {}, deco = {}, rocks = {}, groundType = { floor(21, 900, 400, 200, 200), floor(23, 2900, 400, 200, 200) },
    buildings = { { name = "barn", x = 1000, y = 500, rotation = 0, cheeseID = 21, fortified = 0 },
      { name = "barn", x = 3000, y = 500, rotation = 0, cheeseID = 23, fortified = 0 } } }
  S.define("barn", { floor_cover = { standing = 75 } })
  S.rebuild()
  fortify(1000, 500)
  S.rebuild()
  check(player.groundType[1].cover == 75, "standing = 75 and fortified: " .. player.groundType[1].cover)
  S.strip(player.groundType)
  check(player.groundType[2].cover == 50, "the other barn's floor is still its own: " .. player.groundType[2].cover)
  -- Fortified, at once and with no sight line asked about in between: at least the game's 75, but
  -- as written for a value or a zone of the fortified building's own.
  local box = { -90, -90, 90, 90 }
  local function cover(profile)
    player.groundType, player.buildings[1].fortified = { floor(21, 900, 400, 200, 200) }, 0
    S.define("barn", profile)
    S.rebuild()
    local before = player.groundType[1].cover
    fortify(1000, 500)
    return before .. " " .. player.groundType[1].cover
  end
  for _, c in ipairs({
    { "one value", { floor_cover = 40 }, "40 75" }, { "one over 75", { floor_cover = 90 }, "90 90" },
    { "one for each", { floor_cover = { standing = 40, fortified = 60 } }, "40 60" },
    { "a fortified one alone", { floor_cover = { fortified = 80 } }, "50 80" },
    { "a zone", { zones = { { box = box, cover = 40 } } }, "40 75" }, { "a zone over 75", { zones = { { box = box, cover = 85 } } }, "85 85" },
    { "a zone for each", { zones = { { box = box, cover = 40, when = "standing" }, { box = box, cover = 60, when = "fortified" } } }, "40 60" },
  }) do
    local got = cover(c[2]):gsub("(%d+)%.99", function(n) return n + 1 end):gsub("%.01", "")
    check(got == c[3], c[1] .. ": " .. got)
  end
  check(S.zones({ key = "barn" })[1].state == "fortified", "the zone's state")
  -- A ruin the game fortifies gets another name.
  player.deco[1] = { name = "ruins1", x = 5000, y = 500, size = 10, rotation = 0 }
  S.rebuild()
  local n = #S.zones({ key = "ruins1" })
  player.deco[1].name = "fortified_ruins1"
  S.rebuild()
  local z = S.zones({ key = "ruins1" })
  check(n > 0 and #z == n and z[1].state == "fortified", "a fortified ruin keeps its zones: " .. n .. ", " .. #z)
  -- A cover-only profile follows the map when a man is shot at.
  S.define("barn", { floor_cover = 40 })
  S.rebuild()
  player.buildings[1].fortified, player.groundType = 0, { floor(21, 900, 400, 200, 200) }
  S.checked = -1e9
  player.buildings[#player.buildings + 1] = { name = "barn", x = 9000, y = 500, rotation = 0, cheeseID = 24, fortified = 0 }
  savedByCover({ x = 1000, y = 500 }, { x = 0, y = 500, penetration = 0 })
  check(player.groundType[#player.groundType].cover == 40, "matched again at a shot: " .. player.groundType[#player.groundType].cover)
  S.define("barn", nil)
  player = keep
  S.rebuild()
end

-- Destroyed: the wreck takes the destroyed zones.
destruction(1000, 500, 50)
S.refresh()
local wreck = S.zones({ key = "church" })
local found = false
for _, z in ipairs(wreck) do
  if z.state == "destroyed" then found = z.cover == 20 and z.list == "deco" end
  check(z.object.name ~= "church" or z.object.x ~= 1000, "nothing left of the standing church")
end
check(found, "the wreck's rubble cover")

-- A variant image picks its own profile.
player.buildings[#player.buildings + 1] = { name = "smallHouse", x = 7000, y = 500, rotation = 0, cheeseID = 11, qmArt = "qmmap:example_mod:art/house.png" }
S.rebuild()
check(#S.zones({ key = "example_mod:art/house.png" }) == 1, "the variant's profile")
check(S.changed() > changes, "the count goes up")

-- What is left of it takes the destroyed zones of the variant's profile, by the name QM.Map keeps
-- on the wreck.
S.define("example_mod:art/house.png", { zones = { { kind = "wall", box = { -5, -5, 5, 5 } }, { cover = 33, box = { -50, -50, 50, 50 }, when = "destroyed" } } }, "example_mod")
player.deco[#player.deco + 1] = { name = "smallHouse_destroyed", x = 8000, y = 500, size = 10, rotation = 0, qmWas = "qmmap:example_mod:art/house.png" }
S.rebuild()
local ruin = S.zones({ key = "example_mod:art/house.png", cover = true })
check(#ruin == 1 and ruin[1].object.x == 8000 and ruin[1].state == "destroyed", "the variant's wreck")

-- A window and a door drawn over a whole wall are gaps in it, each for what it lets through.
S.define("ruins1", { zones = {
  { kind = "wall", line = { { -100, 0 }, { 100, 0 } }, thickness = 10 },
  { kind = "window", line = { { -20, 0 }, { 20, 0 } }, thickness = 12 },
  { kind = "door", line = { { 40, 0 }, { 60, 0 } }, thickness = 12 },
} }, "example_mod")
S.rebuild()
check(S.crosses(5000, 400, 5000, 600, "sight") == nil, "sight through the window in the wall")
check(S.crosses(5000, 400, 5000, 600, "move") ~= nil, "the window in the wall still stops movement")
check(S.crosses(5050, 400, 5050, 600, "move") == nil, "through the door in the wall")
local solid = S.crosses(5080, 400, 5080, 600, "sight")
check(solid and solid.kind == "wall", "the wall beside them blocks")
check(S.crosses(5000, 400, 5050, 600, "sight") ~= nil, "a slant that crosses the wall past the window is blocked")

-- One mod's profiles taken away by their keys and put back, as a mod's option to play without
-- them does.
local mine, saved = S.keys("example_mod"), {}
for _, k in ipairs(mine) do saved[k] = S.profile(k); S.define(k, nil) end
check(#S.keys("example_mod") == 0 and #S.keys() == 0, "taken away")
for _, k in ipairs(mine) do S.define(k, saved[k], "example_mod") end
check(table.concat(S.keys("example_mod"), ",") == table.concat(mine, ","), "put back")
check(S.profile("church") == saved.church, "as they were")

-- All profiles gone: the areas go and the floors keep the game's values.
for k in pairs(S.profiles) do S.define(k, nil) end
S.fresh()
for _, g in ipairs(player.groundType) do check(g.qmStructure == nil, "no areas left") end
check(los(1000, 1000, 300, 700) == game.los(1000, 1000, 300, 700), "the game's sight again")
done()
"#,
    );
}

/// A weapon tag or kind a second mod sets: one warning naming both, the last one's kept. The
/// mod comes from the caller (a faction passes its own) or from where the code is.
#[test]
fn weapons_set_by_two_mods_are_warned_about() {
    run(
        &["weapons_runtime.lua"],
        r#"--RUNTIMES--
local said = {}
local here = "example_mod.lua:1"
QM.Log = {
  warn = function(area, text, mod) said[#said + 1] = { area = area, text = text, mod = mod } end,
  where = function() return here end,
  mod_at = function(at) return (at:match("^(.-)%.lua")) end,
}
QM.Weapons.set("m1", { casing = "none" }, "faction_mod")
QM.Weapons.set("m1", { casing = "shell" })
QM.Weapons.set("m1", { casing = "none" })
assert(#said == 1, #said)
assert(said[1].area == "Weapons" and said[1].mod == "example_mod", said[1].mod)
assert(said[1].text == "weapon m1: faction_mod and example_mod both set it; only example_mod's behaviour is kept", said[1].text)
assert(QM.Weapons.get("m1").casing == "none")
-- The same mod again, or a tag after a clear: nothing to say.
QM.Weapons.clear("m1")
here = "other_mod.lua:3"
QM.Weapons.set("m1", { casing = "shell" })
QM.Weapons.kind("heavy", { casing = "big_shell" })
here = "example_mod.lua:9"
QM.Weapons.kind("heavy", { casing = "big_shell" })
assert(#said == 2 and said[2].text:find("^kind heavy: other_mod and example_mod"), said[2] and said[2].text)
-- Code that is no mod's (the game's, QuarterMaster's) claims nothing.
here = "main.lua:5"
QM.Log.mod_at = function() return nil end
QM.Weapons.set("k98", { casing = "none" })
assert(#said == 2)
print("ok")
"#,
    );
}

/// The numbers added after plates: block_front stops a share of the bullets from in front
/// only; morale_damage changes the morale the shooter's fire takes, wherever the game knows who
/// fired; ammo_bonus counts against cover on the ground for that roll only; max_ammo_bonus
/// resizes the magazine, read afresh when the game makes the gun again.
#[test]
fn more_buff_numbers() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "weapons_runtime.lua",
            "buffs_runtime.lua",
        ],
        r#"
function randNbr(n) return n end
local said = {}
function floatyText(d, t) said[#said + 1] = t end
function buffer() end
function buffUpdate() end
function convertedId(id) return id end
function moraleHit(dude, hit) dude.morale = dude.morale - hit end
function ribNoBleed() return false end
function applyLoot() end
-- The game's fire, as far as morale goes: each calls moraleHit on the target.
function weaponFiring(idz) moraleHit(player.deployedTroops[2], 10) end
function soldierHit(a, t) moraleHit(player.deployedTroops[t], 10) end
function smallArmMiss(shooter, target) moraleHit(target, 10) end
-- Cover on the ground saves him when the roll is under 30 less the shooter's penetration.
function savedByCover(dude, shooter) return 25 < 30 - shooter.penetration end
player = { deployedTroops = {} }
--RUNTIMES--
local B = QM.Buffs
local function man(x, y, rot)
  return { x = x, y = y, rotation = rot, faction = "allied", morale = 100, health = 100, dead = 0, buff = {}, penetration = 0,
    weapon = { tag = "m1", ammo = 8, maxAmmo = 8 } }
end
-- He faces right (+x): the game's rotation for a target to the right is atan2(0, -1) + pi/2.
local shield = man(0, 0, math.pi + math.pi / 2)
local front, behind = man(100, 0, 0), man(-100, 0, 0)
player.deployedTroops = { front, shield }
B.define("ex:shield", { time = "lasting", block_front = 1 })
B.give(shield, "ex:shield")
check(B.in_front(shield, front) and not B.in_front(shield, behind), "front and back")
check(__qm_plate_stop(shield, front) == true and said[1] == "blocked", "a bullet from the front is blocked")
check(__qm_plate_stop(shield, behind) == false, "one from behind is not")

B.define("ex:fear", { time = "lasting", morale_damage = 0.5 })
B.give(front, "ex:fear")
weaponFiring(1)
check(shield.morale == 85, "his shot takes half as much again: " .. shield.morale)
soldierHit(1, 2)
check(shield.morale == 70, "and his hit: " .. shield.morale)
smallArmMiss(behind, shield)
check(shield.morale == 60, "someone else's fire, as the game's: " .. shield.morale)
moraleHit(shield, 10)
check(shield.morale == 50 and B.shooter == nil, "no shooter outside a shot")

B.define("ex:ap", { time = "lasting", ammo_bonus = 10 })
check(savedByCover(shield, front) == true, "cover saves him from a plain shot")
B.give(front, "ex:ap")
check(savedByCover(shield, front) == false and front.penetration == 0, "ammo_bonus beats the cover, for that roll only")

B.define("ex:drum", { time = "lasting", max_ammo_bonus = 0.5 })
B.give(front, "ex:drum")
buffUpdate()
check(front.weapon.maxAmmo == 12 and front.weapon.ammo == 8, "a larger magazine: " .. front.weapon.maxAmmo)
front.weapon.maxAmmo, front.weapon.tag, front.weapon.ammo = 30, "tommy", 30
buffUpdate()
check(front.weapon.maxAmmo == 45, "a new gun read afresh: " .. front.weapon.maxAmmo)
B.remove(front, "ex:drum")
buffUpdate()
check(front.weapon.maxAmmo == 30 and front.weapon.ammo == 30, "the buff gone: the game's size")
check(shield.weapon.maxAmmo == 8 and shield.weapon.qmMagBase == nil, "a soldier without it is left alone")
done()
"#,
    );
}

/// The launcher's Vehicles view places turrets with a copy of V.pose_turrets
/// (launcher-ui/src/lib/engine/vehicle.ts). This is the scenario its unit test checks
/// (tests/unit/vehicle.test.ts, "sit at their offset"), here through the runtime: the same
/// numbers, so the two stay one.
#[test]
fn turret_poses_match_the_launcher() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "vehicles_runtime.lua",
        ],
        r#"
love = { timer = { getTime = function() return 0 end } }
player = { deployedVehicles = {}, deployedTroops = {} }
function standarize() end
--RUNTIMES--
local V = QM.Vehicles
local function near(a, b) return math.abs(a - b) < 1e-9 end
local tank = { tag = "sherman", faction = "allied", x = 0, y = 0, rotation = 0, turret = 1,
  turretCurrentAngle = math.rad(90), secondTurret = 0, gunner = 1, health = 100 }
V.set("sherman", { turrets = {
  { id = "cupola", parent = "turret", offset = { 15, -20 }, aims = "target", arc = { -120, 120 } },
  { id = "mg", parent = "cupola", offset = { 0, 10 } },
  { id = "bow", offset = { 20, 58 }, facing = 180 },
} })
V.turrets(tank)
V.tstate[tank].by.cupola.rel = math.rad(30)
local by = {}
for _, t in ipairs(V.turrets(tank)) do by[t.id] = t end
check(near(by.cupola.x, 20) and near(by.cupola.y, 15) and near(by.cupola.angle, math.rad(120)), "the cupola")
check(near(by.mg.x, 20 - 10 * math.sin(math.rad(120))) and near(by.mg.y, 15 + 10 * math.cos(math.rad(120)))
  and near(by.mg.angle, math.rad(120)), "its gun")
check(near(by.bow.x, 20) and near(by.bow.y, 58) and near(by.bow.angle, math.pi), "the bow gun, facing back")
done()
"#,
    );
}

/// A class skill set by two mods: the warning names both and the one that holds, under the
/// later mod (a faction being set up, else the mod whose code called).
#[test]
fn a_skill_set_by_two_mods_names_both() {
    run(
        &["skills_runtime.lua"],
        r#"--RUNTIMES--
local said = {}
local here = "example_mod.lua:1"
QM.Log = {
  warn = function(area, text, mod) said[#said + 1] = { text = text, mod = mod } end,
  where = function() return here end,
  mod_at = function(at) return (at:match("^(.-)%.lua")) end,
}
QM.Skills.set({ class = "rifle", slot = 2, game = "light:3" })
__qm_factions_runtime = { current = { mod_id = "other_mod" } }
QM.Skills.set({ class = "rifle", slot = 2, game = "officer:1" })
__qm_factions_runtime = nil
check(#said == 1, "one warning: " .. #said)
check(said[1].text == "the rifle skill 2 is set by example_mod and by other_mod; other_mod's holds", said[1].text)
check(said[1].mod == "other_mod", "under the later mod")
QM.Skills.set({ class = "rifle", slot = 2, game = "light:3" })
check(#said == 2 and said[2].text == "the rifle skill 2 is set by other_mod and by example_mod; example_mod's holds", said[2] and said[2].text)
done()
"#,
    );
}
/// Ground (zones_runtime.lua): a map type's areas and pieces start their zones, spawns,
/// garrisons and objectives with the battle; a zone is taken, contested and given back; spawns
/// keep their rules and stop with their piece or their zone; a battle from a save goes on; a
/// group's children go round a hand placement it fills; the type's entries are marked.
#[test]
fn zones_and_spawns() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "where_runtime.lua",
            "images_runtime.lua",
            "buffs_runtime.lua",
            "map_runtime.lua",
            "objectives_runtime.lua",
            "waves_runtime.lua",
            "maps_runtime.lua",
            "mapgroups_runtime.lua",
            "obstacles_runtime.lua",
            "zones_runtime.lua",
        ],
        r##"
local state = 1
local function rnd(a, b)
  state = (state * 48271) % 2147483647
  if a == nil then return state / 2147483647 end
  if b == nil then a, b = 1, a end
  return a + state % (b - a + 1)
end
love = { math = { random = rnd, setRandomSeed = function(s) state = (s % 2146483646) + 1 end,
    getRandomState = function() return tostring(state) end, setRandomState = function(s) state = tonumber(s) end },
  graphics = { newImage = function(path) return { getWidth = function() return 100 end, getHeight = function() return 60 end } end } }
function randNbr(n) return rnd(1, n) end
local function img(w, h) return { getWidth = function() return w end, getHeight = function() return h end } end
crate1, bg, cobbleRoad = img(60, 60), img(10, 10), img(120, 600)
function mapSanity() return true end
function roadClear() end
function deleteRelatedCover() end
function buffUpdate() end
local said = {}
function anounceStuff(t) said[#said + 1] = t end
function spawnAxisTroops(x, y)
  player.deployedTroops[#player.deployedTroops + 1] = { x = x, y = y, faction = "axis", health = 100, dead = 0, tag = "axis", weapon = {} }
end
player = { gameType = 1, gameState = 1, gainz = 1, endLine = 6000, missionTime = 0, groundType = {}, deco = {}, placeables = {},
  buildings = {}, forest = {}, rocks = {}, leaves = {}, bgPatch = {}, road = {}, lootables = {}, deployedTroops = {},
  deployedVehicles = {}, skill = {}, bc = {}, screenx = 0, screeny = 0 }
--RUNTIMES--
local Mt, Z, S, E = QM.Maps, QM.Zones, QM.Spawns, QM.Events
local held = {}
QM.AI = { hold = function(d) held[d] = true end, move = function(d, x, y) d.to = { x, y } end }

Mt.define("t:town", { length = 6000,
  roads = { { kind = "cobble", count = 1, from = 3000, to = 3001 } },
  areas = {
    { name = "village", from = 4000, to = 4400, top = 100, bottom = 500, zone = { owner = "axis", take = 4 },
      spawns = { units = { { unit = "base", count = 3 } }, every = 10, first = 5, max_alive = 5, clear = 900, orders = "attack" },
      objective = { kind = "hold", seconds = 3 } },
    { x = 2000, y = 300, radius = 60, kind = "bog", obstacle = true, margin = 10, effects = { "t:bog" } },
    { name = "never", chance = 0, zone = {} },
    { name = "ruins", where = { modes = { "trench" } }, zone = {} },
  },
  groups = {
    posts = { members = { { id = "post", object = "crate", garrison = { units = { { unit = "base", count = 2 } }, radius = 40 },
        objective = { kind = "destroy", id = "posts", title = "Posts" } } },
      count = 2, spacing = 300, area = { from = 5000, to = 5900 } },
    nests = { members = { { id = "nest", object = "crate", spawns = { units = { { unit = "base" } }, every = 3, clear = 0, max_alive = 50 } } }, count = 0,
      children = { stuff = { members = { { id = "bit", object = "crate" } }, per_parent = 2, parent_distance = { min = 80, max = 160 } } } },
  },
  fixed = { { x = 5500, y = 650, group = "nests" } } })
check(Mt.build("t:town", 5), "built")
local areas = Mt.areas()
check(#areas == 2 and areas[1].name == "village" and areas[2].kind == "bog" and areas[2].r == 60, "areas: chance and where: " .. #areas)
check(#QM.Obstacles.list("bog") == 1 and areas[2].obstacle and areas[2].margin == 10, "an area is an obstacle")
local n = {}
for _, q in ipairs(Mt.Groups.pieces()) do n[q.group] = (n[q.group] or 0) + 1 end
check(n["t:town:fixed"] == 1 and n["t:town:nests"] == nil, "a slot is listed once")
check(n["t:town:nests:stuff"] == 2, "its group's children go round it: " .. tostring(n["t:town:nests:stuff"]))
check(#Mt.last_entries == 1 and Mt.last_entries[1][1] == "roads" and Mt.last_entries[1][2] == 1, "the road's entry marked")

-- The battle.
local clock = 0
local function run_to(t)
  while clock < t do
    clock = clock + 1
    player.missionTime = clock
    E.tick()
    if QM.Objectives.get("village") then QM.Objectives.check() end
  end
end
player.gameState = 0
E.tick()
local troops = player.deployedTroops
check(#troops == 4 and held[troops[1]], "garrisons at both posts, holding: " .. #troops)
check(Z.owner("village") == "axis" and Z.get("never") == nil and Z.get("ruins") == nil, "zones")
check(#Z.at(4200, 300) == 1 and #Z.at(10, 10) == 0 and Z.list()[1].box[1] == 4000, "at and list")
local O = QM.Objectives
check(#O.list() == 2 and O.get("village").box and O.get("posts").mark, "objectives: one for the group, one for the area")
for i = #troops, 1, -1 do table.remove(troops, i) end

-- Spawns: first at 5, up to max_alive, on the attack, none too near the squad.
local man = { x = 3000, y = 300, faction = "allied", playerControlled = 1, health = 100, dead = 0 }
troops[1] = man
local spawned = 0
E.on("zone_spawned", function(id, men) if id == "village" then spawned = spawned + #men end end)
run_to(6)
check(spawned == 3 and S.alive("village") == 3, "a group at 5 seconds: " .. spawned)
local one for _, d in ipairs(troops) do if d.qmSpawnZone == "village" then one = d end end
check(one.x >= 3940 and one.x <= 4460 and one.to[1] == 3000, "in the zone, sent at the squad")
run_to(16)
check(S.alive("village") == 5, "cut to max_alive: " .. S.alive("village"))
run_to(27)
check(S.alive("village") == 5, "no more while they live")

-- The nest's come until it is destroyed.
local nests = S.list()
local nest for _, z in ipairs(nests) do if z.id ~= "village" then nest = z end end
check(nest and nest.made > 0, "a piece's spawns")
for i = #player.placeables, 1, -1 do
  local e = player.placeables[i]
  if e.qmGroundId == nest.id then table.remove(player.placeables, i) end
end
run_to(31)
check(#S.list() == 1, "gone with the piece")

-- The squad takes the village: contested first, then alone, then lost ground while it is empty.
local taken = {}
E.on("zone_taken", function(id, side, was) taken[#taken + 1] = id .. ":" .. tostring(side) .. ":" .. tostring(was) end)
man.x, man.y = 4200, 300
local guard = { x = 4200, y = 200, faction = "axis", health = 100, dead = 0 }
for i = #troops, 1, -1 do if troops[i] ~= man then table.remove(troops, i) end end
troops[2] = guard
run_to(33)
check(Z.get("village").held == 0 and Z.owner("village") == "axis", "contested: nobody takes it")
guard.health = 0
run_to(35)
check(Z.get("village").by == "allied" and Z.get("village").held == 2, "being taken: " .. Z.get("village").held)

-- A save here: read back, the battle goes on where it was, with nothing put down twice.
local before = #troops
player.gameState = 1
local ground = player.qmGround
E.lastState = nil
player.gameState = 0
E.tick()
check(player.qmGround == ground and Z.get("village").held == 2 and #troops == before, "a battle from a save goes on")
man.x = 100
run_to(36)
check(Z.get("village").held == 1, "given back while nobody is there")
for i = #troops, 1, -1 do if troops[i] ~= man then table.remove(troops, i) end end
man.x = 4200
run_to(40)
check(Z.owner("village") == "allied" and taken[1] == "village:allied:axis" and said[#said] == "village taken", "taken: " .. tostring(taken[1]))
local made = S.list()[1].made
man.x = 100
run_to(60)
check(S.list()[1].made == made, "no spawns while the enemy does not hold it")
check(Z.set("village", "axis") and said[#said] == "village lost", "set from Lua")
run_to(80)
check(S.list()[1].made > made, "and they come again")
check(QM.Objectives.get("village").state == "met", "the squad alone in it for 3 seconds: " .. QM.Objectives.get("village").held)

-- From Lua, in a battle and before one.
check(S.add("t:x", { area = { x = 1000, y = 300, radius = 50 }, units = { { unit = "base", count = 1 } }, every = 1000, clear = 5000 }), "add")
check(#S.run("t:x") == 1, "run: now, whatever the rules")
Z.define("t:hill", { area = { from = 100, to = 300 }, name = "The hill" })
check(Z.get("t:hill").owner == nil and Z.get("t:hill").box[4] == 720, "nobody's, over the whole height")
player.gameState = 1
E.tick()
check(player.qmGround == nil and #Z.list() == 0, "over with the battle")
player.gameState = 0
E.tick()
check(Z.get("t:hill") ~= nil and Z.owner("village") == "axis", "the next battle starts afresh")
Z.remove("t:hill")
check(Z.get("t:hill") == nil, "removed")
-- Mazocore's world moves back: every x less by the same amount, and what is QuarterMaster's with it.
player.mazocore = { offset = 0 }
E.tick()
Z.define("t:far", { area = { x = 9000, y = 300, radius = 100 }, owner = "axis" })
S.add("t:reserve", { area = { from = 9500, to = 9900 }, units = { { unit = "base" } }, first = 9999 })
local village = Z.get("village")
local moves = 0
E.on("world_moved", function(by) moves = moves + by end)
player.mazocore.offset = 2100
E.tick()
check(moves == 2100 and Z.get("t:far").x == 6900 and Z.get("t:far").y == 300, "a zone moves with it")
check(village == nil or Z.get("village").box[1] == village.box[1] - 2100, "an area's too, once")
Z.define("t:new", { area = { x = 5000, y = 300, radius = 100 }, owner = "axis" })
player.mazocore.offset = 3100
E.tick()
check(Z.get("t:far").x == 5900 and Z.get("t:new").x == 4000, "again, and one made since from where it was made")
Z.start()
check(Z.get("t:far").x == 5900 and Z.get("t:new").x == 4000, "and where they were in a save read in: " .. Z.get("t:far").x .. " " .. Z.get("t:new").x)
-- A spawn zone whose ground is behind the squad sends nothing more; one without an area covers
-- the ground that is the map now.
for i = #troops, 1, -1 do table.remove(troops, i) end
troops[1] = man
man.x = 4000
S.add("t:left", { area = { from = 6000, to = 6500 }, units = { { unit = "base" } }, every = 1, clear = 0, max_alive = 99 })
S.add("t:whole", { units = { { unit = "base" } }, every = 1, clear = 0, max_alive = 99 })
run_to(clock + 5)
local left = S.alive("t:left")
check(left > 0 and #S.run("t:left") == 1, "ahead of the squad: " .. left)
left = S.alive("t:left")
player.mazocore.offset, player.mazocore.floor, player.endLine = player.mazocore.offset + 4200, 2100, 8400
for _, d in ipairs(troops) do d.x = d.x - 4200 end
man.x = 3000
E.tick()
for i = #troops, 1, -1 do if troops[i].qmSpawnZone == "t:whole" then table.remove(troops, i) end end
run_to(clock + 30)
check(S.alive("t:left") == left and #S.run("t:left") == 0, "nothing from behind it: " .. S.alive("t:left") - left)
local low, high = 1e9, 0
for _, d in ipairs(troops) do
  if d.qmSpawnZone == "t:whole" then low, high = math.min(low, d.x), math.max(high, d.x) end
end
check(low >= 2100 - 60 and high > 6000 and high <= 8400 + 60, "over the map as it is now: " .. low .. " to " .. high)
S.remove("t:left")
S.remove("t:whole")
moves = 3100
player.mazocore = nil
E.tick()
check(moves == 3100, "leaving Mazocore is no move")
done()
"##,
    );
}

/// QM.Obstacles in the game's own steering (includes/infantryHazards.lua with the hooks in): a
/// box or circle in the way is walked round, the lookahead and the extra lane steps follow
/// configure, a soldier inside one is not held, the Campaign's player soldiers only when asked,
/// a new map empties the list and Mazocore's shift moves it.
#[test]
fn obstacles_steering() {
    let path = qm_schema::dev_decompile!().join("includes/infantryHazards.lua");
    let Ok(game) = std::fs::read_to_string(&path) else {
        eprintln!("skipping: decompiled game sources not found");
        return;
    };
    let meta = crate::patch::plan::ModMeta {
        features: ["obstacles".to_string()].into_iter().collect(),
        ..Default::default()
    };
    let mut text = game;
    for p in crate::patch::obstacles::build_obstacle_patches(&[meta]) {
        let crate::patch::Patch::Regex(p) = p else {
            panic!("a regex patch")
        };
        let mut rope = crop::Rope::from(text.as_str());
        p.apply("includes/infantryHazards.lua", &mut rope, Path::new("test"))
            .unwrap();
        text = rope.to_string();
    }
    let file = std::env::temp_dir().join(format!("qm_hazards_{}.lua", std::process::id()));
    std::fs::write(&file, &text).unwrap();
    let body = r#"
randNbr = function(n) return 1 end
reset = 0
function mapReset() reset = reset + 1 end
package.loaded["includes/worldOrigin"] = { shift = function(p, delta) return true, delta + 0.125 end }
--RUNTIMES--
local H = dofile([[--FILE--]])
local O = QM.Obstacles
player = { fire = {}, groundType = {}, gameType = 1, endLine = 5000 }
local s = { x = 100, y = 300, targetx = 900, targety = 300, pinned = 0, temporaryStop = 0, onFire = 0,
  playerControlled = 1, skill = 50, spec = "", rotation = 0 }
local function steer() H.refresh(player) return H.steer(player, s) end
check(steer() == nil, "nothing in the way: straight on")
local box = O.add({ x = 250, y = 300, w = 60, h = 60, tag = "crate" }, "example_mod")
local bx, by = steer()
check(bx and math.abs(by - 300) > 30, "a box in the way: a lane round it")
check(O.crossing(100, 300, 900, 300) == box and #O.at(250, 300) == 1 and #O.at(100, 300) == 0, "crossing and at")
check(#O.list("crate") == 1 and #O.list("other") == 0, "list by tag")
O.clear()
check(steer() == nil, "cleared: straight on")
O.add({ x = 250, y = 340, w = 20, h = 20 })
check(steer() == nil, "beside the line: straight on")
O.clear()
O.add({ x = 250, y = 340, w = 20, h = 20, margin = 40 })
check(steer() ~= nil, "a margin brings it into the way")
O.clear()
O.add({ x = 600, y = 300, r = 40 })
check(steer() == nil, "beyond the game's 260 px: not seen yet")
O.configure({ lookahead = 600 })
check(steer() ~= nil, "a longer lookahead sees it")
O.configure({ lookahead = false })
check(O.config().lookahead == nil and steer() == nil, "and back to the game's")
O.configure({ lookahead = { share = 0.9 } })
check(steer() ~= nil, "a share of the way left")
O.configure({ lookahead = { share = 0.9, max = 300 } })
check(steer() == nil, "no further than max")
O.configure({ lookahead = { share = 0.01, min = 600 } })
check(steer() ~= nil, "and no less than min")
O.configure({ lookahead = { share = 2 } })
check(O.config().lookahead.share == 0.01, "a wrong one is refused, the last kept")
O.configure({ lookahead = false })
s.x = 600
check(steer() == nil, "a soldier standing in one is not held by it")
s.x = 100
-- One side's obstacle, and a soldier who ignores one owner's or all.
O.clear()
s.faction = "allied"
O.add({ x = 250, y = 300, r = 30, side = "axis" }, "example_mod")
check(steer() == nil, "the other side's obstacle is not his")
check(O.crossing(100, 300, 900, 300) ~= nil and O.crossing(100, 300, 900, 300, s) == nil, "and crossing says so for him")
s.faction = "axis"
check(steer() ~= nil, "his own side's is")
O.ignore(s, "other_mod")
check(steer() ~= nil, "ignoring another owner's changes nothing")
O.ignore(s, "example_mod")
check(steer() == nil, "ignoring this owner's: straight on")
O.ignore(s, true)
check(steer() == nil, "ignoring all")
O.ignore(s, false)
check(steer() ~= nil, "and back")
s.faction = nil
-- Three boxes touching, across the way: the lane goes round all three.
O.clear()
for _, y in ipairs({ 240, 300, 360 }) do O.add({ box = { 230, y - 30, 270, y + 30 } }) end
O.configure({ chain = 0 })
check(steer() == false, "with no extra lane steps the soldier waits")
O.configure({ chain = 8 })
bx, by = steer()
check(bx and (by < 210 or by > 390), "with them he goes round the whole row (" .. tostring(by) .. ")")
-- The Campaign: the player's own soldiers are the player's to steer, unless a mod asks.
player.gameType = 0
check(steer() == nil, "Campaign: the player's soldier walks where he was sent")
O.configure({ player_soldiers = true })
check(steer() ~= nil, "unless player_soldiers is on")
O.configure({ player_soldiers = false })
player.gameType = 1
-- Many far away cost nothing here: only the cells along the line are looked at.
for i = 1, 3000 do O.add({ x = 3000 + i * 20, y = (i * 37) % 700, r = 10 }) end
check(steer() ~= nil and #O.list() == 3003, "thousands elsewhere on the map")
-- Wrong specs are refused.
check(O.add({ x = 1 }) == nil and O.add({ x = 1, y = 2, w = -3, h = 4 }) == nil, "a spec with no size is refused")
-- Mazocore's shift moves them with the world; a new map empties the list.
local first = O.list()[1]
local x0 = first.x
package.loaded["includes/worldOrigin"].shift(player, 400)
check(first.x == x0 - 400.125, "moved with the world, by the amount the game used")
mapReset()
check(reset == 1 and #O.list() == 0, "a new map: the list is empty")
check(steer() == nil, "and nothing is in the way")
done()
"#
    .replace("--FILE--", &file.display().to_string());
    run(&["events_runtime.lua", "obstacles_runtime.lua"], &body);
    let _ = std::fs::remove_file(&file);
}

/// QM.Particles, QM.Decals and QM.Draw: the game's loop runs as it is unless a taker runs it
/// over part of the list (the game's list standing in while it does); registered types live on
/// QuarterMaster's lists, move as the game's top particles do, are swept, emptied with the map
/// and moved with Mazocore's world; nothing of the game is wrapped until a mod uses them.
#[test]
fn draw_layers() {
    run(
        &["events_runtime.lua", "draw_runtime.lua"],
        r#"
drawn = {}
love = { graphics = { draw = function(img, x) drawn[#drawn + 1] = { img = img, x = x } end,
  setColor = function() end }, math = { colorFromBytes = function(r, g, b, a) return r, g, b, a end } }
local function image(name) return { name = name, getWidth = function() return 10 end, getHeight = function() return 10 end } end
blood1, spark, shell = image("blood1"), image("spark"), image("shell")
gameAdds = 0
function addParticle(p, typez, x, y, r) gameAdds = gameAdds + 1 p.typez, p.sprite, p.x, p.y = typez, typez, x, y end
gameUpdates = 0
function particleUpdate(dt) gameUpdates = gameUpdates + 1 end
function topParticleUpdate(dt) end
swept = 0
function broomerButton() swept = swept + 1 end
resets = 0
function mapReset() resets = resets + 1 end
package.loaded["includes/worldOrigin"] = { shift = function(p, d) return true, d end }
local origUpdate = particleUpdate
player = { gameType = 1, deco = { { name = "blood1", x = 1 }, { name = "blood1", x = 2 }, { name = "blood1", x = 3 } },
  particles = {}, topParticles = {} }
--RUNTIMES--
local function abs_near(a, b) return math.abs(a - b) < 1e-6 end
local D, P, C = QM.Draw, QM.Particles, QM.Decals
check(particleUpdate == origUpdate, "nothing wrapped before a mod uses the layers")
-- The game's loop as the hook hands it over: it draws player.deco.
local seen
local function loop() seen = {} for n = 1, #player.deco do seen[#seen + 1] = player.deco[n].x end end
__qm_layer("decals", loop)
check(#seen == 3 and D.hooked("decals"), "by default the game's loop runs over the game's list")
-- A taker runs it over part of the list.
local mine = player.deco
D.take("decals", function(list, draw) draw({ list[2] }) end, "example_mod")
__qm_layer("decals", loop)
check(#seen == 1 and seen[1] == 2 and player.deco == mine, "a taker draws a part; the game's list is back after")
check(D.taken("decals") == "example_mod", "taken")
D.take("decals", function(list, draw) draw({ list[1] }) error("broken") end, "example_mod")
__qm_layer("decals", loop)
check(player.deco == mine and D.taken("decals") == nil, "a taker that fails is dropped, the list put back")
__qm_layer("decals", loop)
check(#seen == 3, "and the game's loop runs again")
-- Two takers: the last to take it first, what it passes on to the other.
local order = {}
D.take("decals", function(list, draw, _, pass) order[#order + 1] = "culls:" .. #list pass({ list[1], list[2] }) end, "example_culler")
D.take("decals", function(list, draw) order[#order + 1] = "draws:" .. #list draw({ list[2] }) end, "example_drawer")
__qm_layer("decals", loop)
check(table.concat(order, " ") == "draws:3", "one that only draws ends it")
order = {}
D.take("decals", function(list, draw, _, pass) order[#order + 1] = "bakes:" .. #list draw({ list[3] }) pass({ list[1], list[2] }) end, "example_baker", { whole = true })
D.release("decals", "example_drawer")
D.take("decals", function(list, draw, _, pass) order[#order + 1] = "culls:" .. #list pass({ list[2] }) end, "example_culler")
__qm_layer("decals", loop)
check(table.concat(order, " ") == "bakes:3 culls:2" and #seen == 1 and seen[1] == 2, "whole = true goes first, then the rest, then the game's loop: " .. table.concat(order, " "))
check(D.taken("decals", "example_culler") and not D.taken("decals", "example_drawer"), "taken, by whom")
D.take("decals", function(list) error("broken") end, "example_broken")
__qm_layer("decals", loop)
check(#seen == 1 and not D.taken("decals", "example_broken") and D.taken("decals", "example_baker"), "a broken one is dropped, the others still draw")
local ok, err = pcall(__qm_layer, "decals", function() error("the game's loop") end)
check(not ok and tostring(err):find("the game's loop") and D.taken("decals", "example_baker"), "an error in the game's loop is not the taker's")
check(player.deco == mine, "and the list is back")
-- What failed halfway, onto a canvas of its own: the screen and the stack are put back.
do
  local g, canvas, depth = love.graphics, "screen", 2
  g.getCanvas, g.setCanvas = function() return canvas end, function(c) canvas = c end
  g.getStackDepth, g.pop = function() return depth end, function() depth = depth - 1 end
  g.setShader, g.setScissor, g.setBlendMode = function() end, function() end, function() end
  local function halfway() canvas, depth = "baked", depth + 2 error("halfway") end
  check(not pcall(__qm_layer, "decals", halfway) and canvas == "screen" and depth == 2, "an error in the loop leaves no canvas on")
  D.take("decals", halfway, "example_broken")
  __qm_layer("decals", loop)
  check(canvas == "screen" and depth == 2 and not D.taken("decals", "example_broken"), "nor does a taker's")
  g.getCanvas, g.setCanvas, g.getStackDepth, g.pop = nil, nil, nil, nil
end
D.release("decals")
check(D.taken("decals") == nil, "released")
-- Registered decals on QuarterMaster's list, drawn after the game's.
C.register("example_scorch", { image = "blood1" })
check(particleUpdate ~= origUpdate, "registering wraps the game's update")
local d = C.add("example_scorch", 50, 60, 0, 10, { tint = "red", bad = {} })
drawn = {}
__qm_layer("decals", loop)
check(#drawn == 1 and drawn[1].img == blood1 and drawn[1].x == 50 and d.tint == "red" and d.bad == nil, "the registered decal is drawn after the game's")
local custom = 0
C.register("example_mark", { draw = function(e) custom = custom + 1 end, live = true })
C.add("example_mark", 5, 5)
__qm_layer("decals", loop)
check(custom == 1 and C.isLive({ name = "example_mark" }) and not C.isLive(d), "its own draw; live")
local v = D.version.decals
check(C.remove(d) and D.version.decals == v + 1, "remove, and the version moves")
-- Particles: registered on QuarterMaster's list, others through the game.
P.register("example_spark", { setup = function(p) p.sprite = "spark" p.velocity = 60 p.drag = 1 p.lifeSpan = 0.5 end,
  on_death = function(p) died = (died or 0) + 1 end })
local p = P.spawn("example_spark", 100, 100, 0)
check(#P.list() == 1 and p.sprite == "spark" and p.scale == 1 and #player.particles == 0, "a registered type goes on QuarterMaster's list")
local g = P.spawn("smoke1", 1, 1, 0)
check(gameAdds == 1 and player.particles[1] == g, "another goes through the game's addParticle onto its list")
local raw = {}
addParticle(raw, "example_spark", 3, 4, 0)
check(raw.sprite == "spark" and gameAdds == 1, "the game's addParticle gives a registered type its setup")
particleUpdate(0.1)
check(gameUpdates == 1 and p.velocity < 60 and p.y ~= 100, "the game's update runs, then ours moves it")
for _ = 1, 10 do particleUpdate(0.1) end
check(#P.list() == 0 and died == 1, "it ends, once")
-- The image sits on its middle by the sprite setup gives, unless setup sets the offsets.
check(p.xoffset == 5 and p.yoffset == 5, "centered by its sprite: " .. p.xoffset)
P.register("example_corner", { setup = function(q) q.sprite = "spark" q.xoffset = 0 end })
local corner = P.spawn("example_corner", 1, 1, 0)
check(corner.xoffset == 0 and corner.yoffset == 5 and getmetatable(corner) == nil, "an offset set by setup stays")
-- A direction set by setup or update stays, as in the game; a targetRotation of its own is turned to.
P.register("example_aimed", { setup = function(q) q.rotationz = 2 q.lifeSpan = 99 end })
local aimed = P.spawn("example_aimed", 1, 1, 0.5)
for _ = 1, 5 do P.step(aimed, 0.1) end
check(aimed.rotationz == 2, "keeps its direction: " .. aimed.rotationz)
aimed.rotationz = 1
P.step(aimed, 0.1)
check(aimed.rotationz == 1, "and one it is given later")
aimed.targetRotation = 3
P.step(aimed, 0.1)
check(abs_near(aimed.rotationz, 1.1), "turns to a targetRotation of its own")
for i = #P.list(), 1, -1 do table.remove(P.list()) end
local a = P.spawn("example_spark", 1, 1, 0)
P.register("example_ash", { setup = function(q) q.lifeSpan = 99 end, broom = false })
local keep = P.spawn("example_ash", 2, 2, 0)
broomerButton()
check(swept == 1 and #P.list() == 1 and P.list()[1] == keep, "Classic's broom sweeps ours, but not a type that says broom = false")
player.gameType = 0
C.add("example_scorch", 1, 1)
broomerButton()
check(#C.list() == 1, "outside Classic the broom leaves them, as the game's does")
package.loaded["includes/worldOrigin"].shift(player, 100)
check(keep.x == -98, "moved with Mazocore's world")
mapReset()
check(resets == 1 and #P.list() == 0 and #C.list() == 0, "a new map empties them")
-- A type whose own code errors is dropped, the others go on.
for _, where in ipairs({ "setup", "update", "draw", "on_death" }) do
  local t = "example_bad_" .. where
  local def = { setup = function(q) q.lifeSpan = 0.05 end }
  def[where] = function() error("bad " .. where) end
  P.register(t, def)
  local good = P.spawn("example_ash", 1, 1, 0)
  P.spawn(t, 1, 1, 0)
  local after = P.spawn("example_ash", 2, 1, 0)
  __qm_layer("particles", function() end)
  particleUpdate(0.1)
  check(#P.list() == 2 and P.list()[1] == good and P.list()[2] == after and not P.isRegistered(t), where .. ": the type goes, the rest stay")
  check(type(P.spawn(t, 1, 1, 0)) == "table" and #P.list() == 2, where .. ": spawning it again does nothing")
  for i = #P.list(), 1, -1 do table.remove(P.list()) end
end
local on_game = {}
addParticle(on_game, "example_bad_update", 5, 6, 0)
check(on_game.lifeSpan == 0 and on_game.alpha == 0 and on_game.sprite == "pix1", "one made for the game's own list is over at once")
C.register("example_bad_mark", { draw = function() error("bad draw") end })
C.add("example_bad_mark", 1, 1)
C.add("example_scorch", 7, 7)
drawn = {}
__qm_layer("decals", loop)
__qm_layer("decals", loop)
check(#drawn == 2, "a decal type that errors is skipped, the rest are drawn: " .. #drawn)
mapReset()
-- Top particles.
P.register("example_ember", { setup = function(q) q.lifeSpan = 9 end, top = true })
P.spawn("example_ember", 1, 1, 0)
check(#P.list(true) == 1 and #P.list() == 0, "top = true: the top list")
done()
"#,
    );
}

/// The soldiers, animals, vehicles and planes through QM.Draw: takers in turn, a loop run again
/// later in its frame and never past it, the two places, the recruiting ring on the right man, and
/// the vehicles' top parts over those drawn. Nothing is wrapped before a mod uses them.
#[test]
fn draw_layers_again() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "vehicles_runtime.lua",
            "draw_runtime.lua",
        ],
        r#"
local depth, colour, blend, shader = 0, "white", "alpha", nil
love = { timer = { getTime = function() return 0 end }, graphics = {
  setColor = function(r, g, b) colour = (r == 1 and g == 1 and b == 1) and "white" or "other" end,
  setBlendMode = function(m) blend = m end, setShader = function(s) shader = s end, setScissor = function() end,
  getStackDepth = function() return depth end, push = function() depth = depth + 1 end, pop = function() depth = depth - 1 end } }
local said = {}
QM = { Log = { warn = function(_, text) said[#said + 1] = text end } }
local a, b, c = { n = "a" }, { n = "b" }, { n = "c" }
local tank, jeep = { n = "tank", faction = "allied" }, { n = "jeep", faction = "allied" }
player = { deployedTroops = { a, b, c }, neutrals = {}, deployedVehicles = { tank, jeep }, planes = {}, gameState = 0 }
local out, ring, fail, place = {}, nil, false, {}
local function loop(field) return function()
  for i, x in ipairs(player[field]) do
    if field == "deployedTroops" and __qm_recruit(player.deployedTroops[i], ring) then out[#out + 1] = "ring" end
    if field == "deployedTroops" then place[x.n] = __qm_troop_index(x, i) end
    out[#out + 1] = x.n
    love.graphics.setColor(0.2, 0.2, 0.2) love.graphics.setBlendMode("add")
    if fail == field then error("the game's loop") end
  end
end end
function drawState0()
  __qm_layer("soldiers", loop("deployedTroops"))
  __qm_layer("vehicles", loop("deployedVehicles"))
  out[#out + 1] = "/"
  __qm_veh_parts_top()
  __qm_place("sky")
end
local game = drawState0
--RUNTIMES--
local D = QM.Draw
__qm_veh_parts = function(v) out[#out + 1] = "top:" .. v.n end
local function frame() out = {} drawState0() return table.concat(out, " ") end
check(frame() == "a b c tank jeep / top:tank top:jeep" and drawState0 == game, "nobody took anything: as the game does, nothing wrapped")
check(D.run("soldiers", { a }) == false, "no loop outside a frame")
drawState0 = game D.frame_wrapped = false

-- Two in turn, and a part of the list.
check(D.take("soldiers", function(list, draw, _, pass) pass({ list[1], list[3] }) end, "one"), "taken")
check(drawState0 ~= game, "wrapped now")
D.take("soldiers", function(list, draw, _, pass) out[#out + 1] = #list pass(list) end, "two")
check(frame() == "3 a c tank jeep / top:tank top:jeep", "one after the other: " .. frame())
D.release("soldiers", "two")
-- The one the pointer is on, whatever list the loop has.
D.take("soldiers", function(list, draw) draw({ list[3], list[2], list[1] }) end, "one")
ring = 1
check(frame():find("^c b ring a"), "the ring is on the first in the game's list: " .. frame())
check(place.a == 1 and place.b == 2 and place.c == 3, "each man's place in the landing is his own")
ring = nil
-- Errors.
local mine = player.deployedTroops
D.take("soldiers", function(list, draw) draw({ a }) error("broken") end, "one")
frame()
check(player.deployedTroops == mine and not D.taken("soldiers") and D.all.soldiers == nil, "a taker that fails is dropped, the list back")
D.take("soldiers", function(list, draw) draw({ a }) end, "one")
fail = "deployedTroops"
check(not pcall(drawState0) and player.deployedTroops == mine and D.all.soldiers == nil, "an error in the loop puts it back")
QM.Events.tick()
check(D.run("soldiers", { a }) == false, "and the loop is let go")
fail = false

-- Left out, then run from a place, twice, and from another layer.
local got = {}
D.at("sky", function() got[1] = D.run("soldiers", { b }) got[2] = D.run("soldiers", { c, b }) got[3] = D.run("planes", {}) got[4] = colour .. blend end, "one")
check(frame():find("/ top:tank top:jeep b c b$"), "over what was there: " .. frame())
check(got[1] and got[2] and got[3] == false, "false for a loop that has not come")
check(got[4] == "whitealpha", "the colour and blend are plain after it")
check(D.run("soldiers", { b }) == false, "and nothing after the frame")
D.take("vehicles", function(list, draw) D.run("soldiers", { c }) draw(list) end, "one")
check(frame():find("^a c tank jeep"), "from another layer")
-- A vehicle left out has no top parts; one run after them gets its own.
D.take("vehicles", function(list, draw) draw({ jeep }) draw({ jeep }) end, "one")
D.at("sky", function() D.run("vehicles", { tank }) end, "one")
check(frame() == "a jeep jeep / top:jeep tank top:tank", "top parts over those drawn, once each: " .. frame())
check(D.run("decals", {}) == false and D.take("nothing", print) == false and D.at("nowhere", print) == false, "wrong names")

-- A place whose drawing fails is dropped, its graphics state too.
D.off("one")
local n = 0
D.at("sky", function() love.graphics.push() error("bad") end, "bad")
D.at("sky", function() n = n + 1 end, "good")
said = {}
frame() frame()
check(n == 2 and #D.places.sky == 1 and depth == 0 and #said == 1, "dropped and said once, the other goes on")
D.at("sky", function() n = n + 10 end, "good")
frame()
check(n == 12, "an owner has one a place")
check(D.off("good") == 1 and #D.places.sky == 0, "taken away")
done()
"#,
    );
}

/// The game, as far as QM.Camera needs it.
const CAMERA_GAME: &str = r#"
randNbr = function(n) return n end
local px, py = 0, 0
love = { graphics = {}, keyboard = { isDown = function() return false end },
  mouse = { getPosition = function() return px, py end, getX = function() return px end, getY = function() return py end } }
xmomentum, ymomentum = 0, 0
local scrolled = 0
function screenControl(dt) scrolled = scrolled + 1 end
"#;

/// QM.Camera: off until a mod lists a feature, the game's numbers at zoom 1 on a map 720 high, and
/// the screen and the map apart when zoomed or on a taller map.
#[test]
fn camera_positions_and_limits() {
    let game = r#"
package.loaded.qm = { features = "--FEATURES--" }
player = { gameState = 0, gameType = 0, landed = 1, endLine = 12600, screenx = 0, screeny = 0, masterScreenx = 0, masterScreeny = 0,
  qmMapHeight = 2400, deployedTroops = {} }
--RUNTIMES--
local C = QM.Camera
local function near(a, b) return math.abs(a - b) < 0.001 end
"#;
    let off = r#"
check(C.height() == 720 and __qm_y(720) == 720 and __qm_mid() == 360, "no feature listed: the game's height")
check(C.configure({ zoom = true }) == false and C.on_screen(function() end) == nil and not C.installed, "and nothing is put in")
check(C.set_zoom(2) == false and C.zoom() == 1, "no zoom")
done()
"#;
    let on = r#"
check(C.height() == 2400, "the map's own height")
for _, k in ipairs({ { "landed", 0 }, { "mazocore", {} } }) do
  local was = player[k[1]]
  player[k[1]] = k[2]
  check(C.height() == 720, k[1] .. ": the game's view")
  player[k[1]] = was
end
for _, bad in ipairs({ { min = 2, max = 1 }, { min = 0.01 }, { step = 1 }, { start = 5 }, 3 }) do
  check(C.configure({ zoom = bad }) == false, "a wrong zoom is refused")
end
check(C.configure({ zoom = { min = 0.2, max = 3 } }) and C.installed, "zoom set in a battle is on at once")
C.look(5000, 1200)
check(player.screenx == 4360 and player.screeny == 840, "look: the spot in the middle")
C.look(-500, 9999)
check(player.screenx == 0 and player.screeny == 1680, "and never past the map's edges")
C.look(5000, 1200)
local mx, my = C.to_map(300, 200)
check(mx == 4660 and my == 1040, "at zoom 1 the map is the screen moved by the camera")
check(C.set_zoom(2, 300, 200), "a zoom")
local nx, ny = C.to_map(300, 200)
check(near(nx, mx) and near(ny, my), "what is under the spot stays there")
local sx, sy = C.to_screen(nx, ny)
check(near(sx, 300) and near(sy, 200), "there and back")
local x0, y0, x1, y1 = C.view()
check(near(x1 - x0, 640) and near(y1 - y0, 360), "twice as close: half as much of the map")
px, py = 300, 200
local a, b, c, d = C.mouse()
check(a == 300 and b == 200 and near(c, mx) and near(d, my), "the pointer, on the screen and on the map")
C.set_zoom(0.01)
check(near(C.zoom(), 720 / 2400), "no wider than the map is high")
player.qmMapHeight = nil
C.set_zoom(0.01)
check(C.zoom() == 1, "so not at all on the game's own height")
C.configure({ zoom = { min = 0.2, beyond = true } })
C.set_zoom(0.01)
check(near(C.zoom(), 0.2), "unless beyond is set")
check(not C.button({ id = "example" }), "a button needs its place and size")
done()
"#;
    for (features, body) in [(",events,", off), (",camera,tall_maps,", on)] {
        let game = game.replace("--FEATURES--", features);
        run(
            &["camera_runtime.lua"],
            &format!("{CAMERA_GAME}{game}{body}"),
        );
    }
}

/// QM.AI's sight cones and prints: the game's all-round sight until one is asked for, a cone ahead
/// of the soldier after, roused by a shot near by, and prints left, followed and faded.
#[test]
fn ai_sight_and_tracks() {
    run(
        &["ai_runtime.lua", "orders_runtime.lua"],
        r#"
randNbr = function(n) return n end
for _, n in ipairs({ "infantryUpdate", "vehicleUpdate", "soldierAI", "vehicleVsInfantry", "vehicleVsVehicle", "weaponFiring", "weaponFiring2", "createExplosion", "mapReset" }) do _G[n] = function() end end
local asked = 0
function los2(a, b) asked = asked + 1 return true end
los3 = los2
player = { deployedTroops = {}, deployedVehicles = {} }
--RUNTIMES--
local A = QM.AI
local function man(id, x, y, side)
  local d = { id = id, x = x, y = y, targetx = x, targety = y, faction = side, health = 100, maxHealth = 100, dead = 0, targetPointer = 0, rotation = math.rad(90) }
  table.insert(player.deployedTroops, d)
  return d
end
local s, e = man(1, 1000, 300, "axis"), man(2, 1300, 300, "allied")
local game = los2
check(A.sees(s, e) and los2 == game, "all round, and nothing wrapped, until a cone is asked for")
check(A.sight({ side = "axis", height = 3 }, true) == false and A.sight(s, "far") == false, "a wrong filter or cone is refused")
check(A.sight({ side = "axis" }, { angle = 90, near = 50, alert = 2, hear = 400 }), "a cone for a side")
-- 90 degrees is the way the game's Germans come in: to the left.
check(math.abs(math.cos(A.sight_of(s).facing) + 1) < 0.001, "he faces left")
asked = 0
check(los2(s, e) == false and asked == 0, "behind him: not seen, and the game isn't asked")
check(los2(e, s) == true, "the other side sees as before")
e.x = 700
check(los2(s, e) == true, "ahead: the game decides")
e.y = 640
check(los2(s, e) == false, "past the cone's edge")
e.x, e.y = 1030, 300
check(los2(s, e) == true, "close behind him: noticed")
e.x = 1300
A.noise(1300, 300, "allied", 200)
infantryUpdate(0.5)
check(los2(s, e) == false, "a quiet shot doesn't rouse him")
infantryUpdate(1)
A.noise(1300, 300, "allied")
infantryUpdate(0.3)
check(los2(s, e) == true and A.sight_of(s).alerted, "one he hears does")
for _ = 1, 12 do infantryUpdate(0.25) end
check(los2(s, e) == false, "for a while")
weaponFiring2(2)
infantryUpdate(0.3)
check(los2(s, e) == true, "a shot at a vehicle is heard too")
for _ = 1, 12 do infantryUpdate(0.25) end
A.sight(s, false)
check(los2(s, e) == true and A.sight_of(s) == nil, "false: the game's own sight, no cone to tell of")
A.sight(s, 200)
e.x, e.y = 1000, 0
check(los2(s, e) == true, "his own cone beats the side's")

-- Prints.
check(A.tracks({ side = "allied" }, { every = 40, life = 5 }), "prints for a side")
for x = 0, 400, 20 do e.x, e.y = x, 600 infantryUpdate(0.25) end
local l = A.tracks_at(200, 600, 1000, "allied")
check(#l >= 8 and l[1].n == l[2].n + 1 and l[1].x > l[2].x, "left as he walks, the freshest first")
check(#A.tracks_at(200, 600, 1000, "axis") == 0, "none by those who don't")
check(#A.tracks_at(200, 600, 50) <= 3, "within reach only")
for _ = 1, 30 do infantryUpdate(0.25) end
check(#player.qmTracks == 0, "and they fade")
for x = 0, 400, 20 do e.x = x infantryUpdate(0.25) end
mapReset()
check(player.qmTracks == nil, "a new map has none")
done()
"#,
    );
}

/// QM.Damage without the combat events and with them: handlers in order, one that fails, wounds
/// and kills of a mod's own, and who and what soldier_killed names for them.
#[test]
fn damage_from_lua() {
    for combat in [false, true] {
        let mut runtimes = vec!["events_runtime.lua"];
        if combat {
            runtimes.push("combat_events_runtime.lua");
        }
        runtimes.push("damage_runtime.lua");
        run(
            &runtimes,
            r#"
player = { deployedTroops = {}, deployedVehicles = {}, gameState = 0 }
local loot, calls = 0, {}
function dropLoot() loot = loot + 1 end
function death(d, by) calls[#calls + 1] = by or "nobody" if d.health <= 0 and d.dead == 0 then d.dead = 1 end end
local gameDeath = death
local said = {}
QM = { Log = { warn = function(_, text) said[#said + 1] = text end } }
--RUNTIMES--
local M, E = QM.Damage, QM.Events
local kills = {}
if E.combat then E.on("soldier_killed", function(v, k, w) kills[#kills + 1] = { v = v, k = k, w = w } end) end
check((death ~= gameDeath) == (E.combat ~= nil), "wrapped only for one that listens")
local function man(id, health) local s = { id = id, faction = "axis", x = 0, y = 0, health = health or 100, dead = 0, called = 0, weapon = { tag = "kar98" } } table.insert(player.deployedTroops, s) return s end
local function told(v, k, w, what) if E.combat then local l = kills[#kills] check(l and l.v == v and l.k == k and l.w == w, what .. ": " .. tostring(l and l.w)) end end
local gi = man(1) gi.faction = "allied"

-- The handlers in turn, each with what the last left; one that fails goes.
local a = man(2)
M.on(function(_, n) return n * 2 end, "double")
M.on(function() error("bad") end, "bad")
M.on(function(_, n, src) if src.kind == "gas" then return n - 5 end end, "less")
check(M.deal(a, 10, { kind = "gas" }) == 15 and a.health == 85, "doubled, then five less: " .. a.health)
check(#M.handlers == 2 and #said == 1, "the one that failed is gone")
check(M.deal(a, 10) == 20 and a.health == 65, "no kind: other")
check(M.off("double") == 1 and M.off("less") == 1, "taken away")

-- Down at 9, dead at 0 or less, with who and what.
check(M.deal(a, 56, { by = gi, kind = "poison" }) == 56 and a.health == 9 and a.dead == 0 and loot == 1, "down, his loot dropped")
check(calls[#calls] == 1, "the killer's id to the game")
a.called, a.health = 1, 5
M.deal(a, 20, { by = gi, weapon = "example_mod:dart", kind = "poison" })
check(a.dead == 0 and loot == 1, "one already down is left to the game")
death(a)
check(a.dead == 1, "which has him die a frame later")
told(a, gi, "example_mod:dart", "the killer and the weapon, a frame later")
local b, src = man(3), { by = gi }
M.deal(b, 40, src) M.deal(b, 80, src)
check(b.dead == 1, "dead")
told(b, gi, nil, "no kind: no weapon")
local tank = { id = 9, faction = "allied", health = 100, dead = 0 }
local c = man(4)
M.deal(c, 200, { by = tank, kind = "ram" })
check(calls[#calls] == "nobody", "a vehicle has no id to give")
told(c, tank, "ram", "a vehicle as the killer")
check(M.deal(c, 5) == 0 and M.kill(c) == false, "the dead take nothing")

-- kill: let through, refused, lessened.
local d, seen = man(5, 300), nil
M.on(function(_, n, s) seen = { n = n, lethal = s.lethal, kind = s.kind, source = s } end, "sees")
local trap = { by = gi, kind = "trap", mark = {} }
check(M.kill(d, trap) == true and d.dead == 1 and d.health == 0, "killed whatever his health")
check(seen.n == 600 and seen.lethal == true and seen.kind == "trap", "asked as about a lethal wound")
check(seen.source == trap, "with the caller's own table")
check(trap.lethal == nil, "which is no kill's when he uses it again")
told(d, gi, "trap", "the trap")
local e, left = man(6), 0
M.on(function() return left end, "vest")
check(M.kill(e) == false and e.health == 100, "refused")
left = 40
check(M.kill(e) == false and e.health == 60 and e.dead == 0, "lessened: he loses that")
left = 55
check(M.kill(e) == false and e.health == 5 and e.dead == 0, "down at the worst")
left = 5
check(M.kill(e) == true and e.dead == 1, "no more than he has left: dead")
M.off("vest")
local down, dropped = man(8, 5), loot
down.called = 1
check(M.kill(down, { by = gi, kind = "trap" }) == true and down.dead == 1 and loot == dropped, "one already down dies of it at once, his loot dropped before")
told(down, gi, "trap", "and is told")

-- A handler that wounds the same soldier from inside.
local f, once = man(7), false
M.on(function(s, n) if not once then once = true M.deal(s, 10) end return n end, "again")
M.deal(f, 20)
check(f.health == 70, "both wounds land")

-- A blast from the game's hooks: whose it was, wounding or lethal, with no listener for the events.
if E.combat then
  local g, blast = man(9), { tag = "faustExplosion", x = 0, y = 0 }
  function createExplosion() __qm_hurt(g, 30, "blast", blast) end
  function soldierHit2() end
  E.combat.installed = false
  M.install()
  check(M.installed and E.combat.installed, "QM.Damage puts the combat events' hooks in")
  createExplosion("faustExplosion", 0, 0, gi)
  check(seen.source.by == gi and seen.source.explosion == blast, "a wound knows whose blast it is")
  function createExplosion() __qm_kill(g, "blast", blast) end
  E.combat.installed = false
  E.combat.install()
  createExplosion("faustExplosion", 0, 0, gi)
  check(seen.lethal and seen.source.by == gi, "and so does a lethal one")
end

if E.combat then
  local n, watch = 0, 0
  for _, k in ipairs(kills) do if k.v == d then n = n + 1 end end
  check(n == 1, "told once")
  -- The dead go straight to the game's function, also one nobody was told of (from a save).
  local old = setmetatable({}, { __index = function(_, k) if k == "dead" then return 1 elseif k == "health" then watch = watch + 1 return 0 end end })
  death(old)
  check(watch == 1, "a dead man is not looked at: " .. watch)
end
done()
"#,
        );
    }
}

/// Fires: one with a time keeps its size, never spreads and burns that long through the game's
/// own update; one with no time is the game's; a puff of flame lights whoever is in it.
#[test]
fn fires() {
    run(
        &["events_runtime.lua", "fire_runtime.lua"],
        r#"
function randNbr(n) return 1 end
function inWater(f) return f.wet == true end
-- The game's update, as far as these checks need it: a second off, growth, a baby, and Classic's
-- fire gone once it lights someone.
function fireUpdate()
  for i = #player.fire, 1, -1 do
    local f = player.fire[i]
    f.burnTime = f.burnTime - 1
    if inWater(f) or f.burnTime <= 0 then table.remove(player.fire, i)
    else
      f.size = f.size + 0.1
      if f.babies < f.size / 10 then f.babies = f.babies + 1 player.fire[#player.fire + 1] = { x = f.x, y = f.y, size = 0.1, burnTime = 9, babies = 9 } end
      if f.lit then table.remove(player.fire, i) end
    end
  end
end
player = { fire = {}, deployedTroops = {}, particles = {}, missionTime = 100, gameType = 1, bcModRain = 0 }
--RUNTIMES--
local F = QM.Fire
local f = F.start(10, 20, { size = 8, time = 5 })
check(#player.fire == 1 and f.size == 0.8 and f.qmUntil == 105, "a fire that burns five seconds")
for i = 1, 4 do player.missionTime = 100 + i fireUpdate() end
check(player.fire[1] == f and #player.fire == 1 and f.size == 0.8, "still there at its size, with no others")
player.missionTime = 105 fireUpdate()
check(#player.fire == 0, "out after its time")
local l = F.start(10, 20, { time = "lasting" })
l.lit = true
player.missionTime = 5000
for _ = 1, 50 do fireUpdate() end
check(player.fire[1] == l and #player.fire == 1, "a lasting one burns on, though it lights someone")
l.wet = true fireUpdate()
check(#player.fire == 0, "water puts it out")
F.start(0, 0, { size = 4 }) F.start(500, 0, { size = 4, time = "lasting", spreads = true })
fireUpdate()
check(#player.fire > 2, "the game's own and one that spreads do")
check(F.out(0, 0, 10) >= 1, "put out by hand")
check(F.start("x", 2) == nil, "no place, no fire")

local function man(x, y, side) local s = { x = x, y = y, faction = side, health = 100, dead = 0, onFire = 0 } table.insert(player.deployedTroops, s) return s end
-- Facing 0 is down the map: ahead is y growing.
local near, wide, far, friend, back = man(0, 100, "axis"), man(90, 100, "axis"), man(0, 400, "axis"), man(10, 150, "allied"), man(0, -50, "axis")
local lit = F.spray({ x = 0, y = 0, rotation = 0, faction = "allied" }, { range = 300, cone = 20, friendly = false })
check(#lit == 1 and near.onFire == 1, "the one ahead burns")
check(wide.onFire == 0 and far.onFire == 0 and back.onFire == 0, "not one beside it, out of reach or behind")
check(friend.onFire == 0, "friendly = false spares its own")
F.spray({ x = 0, y = 0, rotation = 0, faction = "allied" }, { range = 300, cone = 20 })
check(friend.onFire == 1, "without it they burn too")
F.spray({ x = 0, y = 0, rotation = -math.pi / 2, faction = "allied" }, { range = 300, cone = 60 })
check(wide.onFire == 1, "turned towards him")
done()
"#,
    );
}

/// QM.Files on a stand-in for files.rs: what isn't there is nil, a refusal is nil with one line
/// that names who asked, and without the loader there is nothing to find.
#[test]
fn files_of_a_mod() {
    run(
        &["files_runtime.lua"],
        r#"
local disk = { ["packs/a.txt"] = "one", ["packs/empty.txt"] = "", ["pic.png"] = "PNG", ["bad.png"] = "BAD" }
local stub = {
  mods = 'return {{id="base_mod",name="Base",version="1.0.0",needs={}},{id="example_mod",name="Example",version="1.2.0",needs={"base_mod"}}}',
  mod_list = function(id, folder)
    if folder == ".." then return false, "it leads out" end
    if id == "example_mod" and folder == "" then return "bad.png\npacks/\npic.png" end
    return ""
  end,
  mod_file = function(id, path)
    if path == ".." then return false, "it leads out" end
    if id == "example_mod" and path == "" then return "C:/Mods/Example" end
    if id == "example_mod" and disk[path] then return "C:/Mods/Example/" .. path end
  end,
  mod_read = function(id, path)
    if path == ".." then return false, "it leads out" end
    if id == "example_mod" then return disk[path] end
  end,
}
package.loaded.qm = stub
love = {
  filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end },
  graphics = { newImage = function(d) if d.bytes == "BAD" then error("no picture") end return { image = d.name } end },
  image = { newImageData = function(d) return { pixels = d.name } end },
}
local said = {}
QM = { Log = { warn = function(area, text) said[#said + 1] = text end, where = function() return "@example.lua:7" end } }
--RUNTIMES--
local F = QM.Files
local mods = F.mods()
check(#mods == 2 and mods[2].id == "example_mod" and mods[2].needs[1] == "base_mod", "the mods, in order")
mods[1].id = "changed"
check(F.mods()[1].id == "base_mod", "each time a copy")
check(table.concat(F.list("example_mod"), "|") == "bad.png|packs/|pic.png", "the mod's own folder")
check(#F.list("example_mod", "none") == 0 and #F.list("other_mod") == 0 and #F.list() == 0, "nothing there: an empty list")
check(F.path("example_mod") == "C:/Mods/Example" and F.path("example_mod", "pic.png") == "C:/Mods/Example/pic.png", "paths")
check(F.read("example_mod", "packs/a.txt") == "one" and F.read("example_mod", "packs/empty.txt") == "", "bytes")
check(F.path("example_mod", "x") == nil and F.read("other_mod", "pic.png") == nil and F.image("example_mod", "x.png") == nil, "not there: nil")
check(F.image("example_mod", "pic.png").image == "pic.png" and F.image_data("example_mod", "pic.png").pixels == "pic.png", "pictures")
check(#said == 0, "and no line for any of it")
check(F.path("example_mod", "..") == nil and F.path("example_mod", "..") == nil, "refused")
check(#said == 1 and said[1] == 'QM.Files.path("example_mod", "..") in @example.lua:7 gives nothing: it leads out', "one line: " .. tostring(said[1]))
check(#F.list("example_mod", "..") == 0 and F.read("example_mod", "..") == nil and #said == 3, "a line for each call")
check(F.image("example_mod", "bad.png") == nil and said[4]:find("no picture"), "a file that is no picture")

-- Without the loader's members.
for k in pairs(stub) do stub[k] = nil end
check(#F.mods() == 0 and #F.list("example_mod") == 0, "no mods, no lists")
check(F.path("example_mod") == nil and F.read("example_mod", "pic.png") == nil and F.image("example_mod", "pic.png") == nil, "and no files")
done()
"#,
    );
}

/// QM.Bodies: whose numbers hold, the chance of a hit and of cover over many rolls, a body's nearest
/// point by its radius or a shape, clicks and circles; nothing is wrapped until it is used.
#[test]
fn bodies() {
    run(
        &["ai_runtime.lua", "bodies_runtime.lua"],
        r#"
math.randomseed(7)
love = { math = { random = math.random } }
function randNbr(n) return math.random(1, n) end
function distanceCheck(a, b, c, d) return math.sqrt((a - c) ^ 2 + (b - d) ^ 2) end
function distanceCheck2(a, b) return distanceCheck(a.x, a.y, b.x, b.y) end
local seen
function los(x1, x2, y1, y2) seen = { x1, y1, x2, y2 } return true end
player = { gameType = 0, deployedTroops = {}, deployedVehicles = {}, groundType = {} }
-- The game's cover: the first ground he stands on. One-sided ground lies between him and midpoint.
local function inside(s, g) if g.radius ~= 0 then return distanceCheck2(s, g) < g.radius end return s.x > g.x and s.x < g.x + g.width end
function getCoverPointer(s) for i, g in ipairs(player.groundType) do if inside(s, g) then return i end end return -1 end
function oppositeOfCover(s, from, g) if g.midpoint < s.x then return from.x < g.midpoint end return from.x > g.midpoint end
function savedByCover(s, shooter)
  local g = player.groundType[getCoverPointer(s)]
  if not g then return false end
  local sided = g.radius == 0 and g.midpoint ~= 0
  if sided and not oppositeOfCover(s, shooter, g) then return false end
  return randNbr(100) <= g.cover - shooter.penetration and (shooter.spec ~= "sniper" or g.radius == 0 and not sided)
end
function blastSave(s, explo)
  local g = player.groundType[getCoverPointer(s)]
  if not g or distanceCheck2(s, explo) >= explo.fragRadius * 2 then return false end
  if g.midpoint ~= 0 and not oppositeOfCover(s, explo, g) then return false end
  return randNbr(100) <= g.cover
end
function luftSave(s) if s.faction == "axis" and s.tag == "luft" and getCoverPointer(s) ~= -1 and randNbr(100) <= 25 then return true end return false end
local game = { savedByCover, blastSave, luftSave }
__qm_wrap = function(name, make) _G[name] = make(_G[name]) end
--RUNTIMES--
local B = QM.Bodies
local said = {}
QM.Log = { warn = function(area, text) said[#said + 1] = text end }
local function man(side, tag, spec) return { x = 500, y = 300, faction = side, tag = tag or side, spec = spec or "rifle", weapon = { tag = "m1" } } end
local function share(fn) local n = 0 for _ = 1, 10000 do if fn() then n = n + 1 end end return n / 10000 end
local function near(got, want, by) return math.abs(got - want) <= (by or 0.02) end

local s, sarge = man("allied"), man("allied", "sarge")
check(B.get(s).click == 25 and B.get(s).hit_chance == 1 and B.get(s).radius == 0 and B.get(s).cover_scale == 1 and B.get(s).ring == 1, "the game's numbers")
B.shape(function() return nil end)
check(savedByCover == game[1] and blastSave == game[2] and luftSave == game[3], "nothing wrapped yet")

-- Whose numbers hold.
B.set({ side = "allied" }, { hit_chance = 2, radius = 10 })
check(savedByCover ~= game[1], "wrapped with the first rule")
B.set({ unit = "sarge" }, { hit_chance = 3 })
check(B.get(s).hit_chance == 2 and B.get(sarge).hit_chance == 3 and B.get(sarge).radius == 10, "the last rule that has a key")
B.set(sarge, { radius = 40 }) B.set(sarge, { ring = 2 })
check(B.get(sarge).radius == 40 and B.get(sarge).ring == 2 and B.get(sarge).hit_chance == 3 and sarge.qmBody.radius == 40, "his own first, kept on him")
B.set({ side = "allied" }, { hit_chance = 4 })
check(#B.rules == 2 and B.get(s).hit_chance == 4 and B.get(s).radius == 10 and B.get(sarge).hit_chance == 4, "a rule set again is the last, with its other keys")
s.faction, s.tag = "axis", "axis"
check(B.get(s).hit_chance == 1, "a man who changes sides")
s.faction, s.tag = "allied", "allied"
B.clear({ side = "allied" }) B.clear(sarge)
check(B.get(s).hit_chance == 1 and B.get(sarge).hit_chance == 3 and sarge.qmBody == nil, "cleared")
local car = { x = 0, y = 0, faction = "allied", tag = "sherman" }
B.set({}, { radius = 50 })
check(B.get(car).radius == 0 and __qm_body_dist(car, 30, 40) == 50 and __qm_body_dist(s, 500, 340) == 0, "everyone, but no vehicle")
B.clear({}) B.clear({ unit = "sarge" })
check(#B.rules == 0 and #said == 0, "nothing said so far")
B.set(s, { radius = 301, size = 2, click = 5 }) B.set({ squad = 1 }, { ring = 2 }) B.set(3, {})
check(s.qmBody == nil and #said >= 5, "wrong keys, values and filters are left out: " .. #said)
B.set(s, { click = 0, ring = 11 })
check(s.qmBody.click == 0 and s.qmBody.ring == nil and said[#said]:find("0.2 to 10"), "the rest is kept, and the limits said")
B.clear(s)

-- Hits.
for _, k in ipairs({ 0, 0.5, 2 }) do
  B.set(s, { hit_chance = k })
  local got = share(function() return randNbr(100) < __qm_body_hit(s, 31) end)
  check(near(got, 0.3 * k), "a shot at him, times " .. k .. ": " .. got)
  -- A vehicle's gun, 20 off its dice for a near target.
  local gun = { skill = 11, vehicleTarget = 0 }
  player.deployedTroops[1] = s
  got = share(function() return __qm_body_dice(randNbr(100), gun, 1) - 20 < gun.skill end)
  check(near(got, 0.3 * k), "a vehicle's gun, times " .. k .. ": " .. got)
  gun.vehicleTarget = 1
  check(__qm_body_dice(7, gun, 1) == 7 and __qm_body_dice(7, { vehicleTarget = 0 }, 9) == 7, "at a vehicle, or nobody: as it was")
end

-- Cover.
local rifle, sniper, blast = { x = 0, y = 300, penetration = 0, spec = "" }, { x = 0, y = 300, penetration = 0, spec = "sniper" }, { x = 0, y = 300, fragRadius = 1000 }
local crater, wall = { x = 500, y = 300, radius = 50, cover = 40, midpoint = 0 }, { x = 400, y = 200, radius = 0, width = 200, length = 200, cover = 40, midpoint = 0 }
local hedge = { x = 450, y = 200, radius = 0, width = 100, length = 200, cover = 40, midpoint = 450 }
for _, k in ipairs({ 0, 0.5, 1, 1.5, 5 }) do
  B.set(s, { cover_scale = k })
  local want = math.min(1, 0.4 * k)
  for name, g in pairs({ crater = crater, wall = wall, hedge = hedge }) do
    player.groundType = { g }
    local shot, boom = share(function() return savedByCover(s, rifle) end), share(function() return blastSave(s, blast) end)
    check(near(shot, want) and near(boom, want), name .. ", times " .. k .. ": " .. shot .. ", " .. boom)
  end
end
player.groundType = { hedge }
local behind = { x = 900, y = 300, penetration = 0, spec = "", fragRadius = 1000 }
check(share(function() return savedByCover(s, behind) or blastSave(s, behind) end) == 0, "a hedge does nothing against his own side of it")
check(share(function() return savedByCover(s, sniper) end) == 0, "nor against a sniper")
player.groundType = { crater }
check(share(function() return savedByCover(s, sniper) end) == 0, "a crater neither")
player.groundType = { wall }
check(share(function() return savedByCover(s, sniper) end) == 1, "all-round cover does")
check(share(function() return blastSave(s, { x = 0, y = 300, fragRadius = 100 }) end) == 0, "too far to be saved from")
local axis, luft = man("axis"), man("axis", "luft")
B.set({ side = "axis" }, { cover_scale = 5 })
check(share(function() return luftSave(axis) end) == 0 and near(share(function() return luftSave(luft) end), 0.25), "the Luftwaffe's save stays the Luftwaffe's")
B.set({ side = "axis" }, { cover_scale = 0 })
check(share(function() return luftSave(luft) end) == 0, "and is less with less cover")
player.groundType = {}
check(share(function() return savedByCover(s, rifle) end) == 0, "no ground, no cover")
-- Classic: a blast in the same trench.
player.groundType, ClassicBalance = { wall }, { active = function() return true end }
package.loaded["includes/classicDefenses"] = { blastChance = function() return 0 end }
blastSave, B.installed = function() return false end, false
B.install()
check(share(function() return blastSave(s, blast) end) == 0, "no save from a blast in his own trench")

-- The nearest point.
B.clear(s)
check(__qm_body_dist(s, 500, 400) == 100 and __qm_body_los(s, 500, 400) and seen[3] == 500 and seen[4] == 300, "his middle")
B.set(s, { radius = 60 })
check(__qm_body_dist(s, 500, 400) == 40 and B.distance(s, 500, 350) == 0, "from his edge")
__qm_body_los(s, 500, 400) check(seen[4] == 360, "seen at his edge")
local answer
B.shape(function(who, x, y) if who == s then return answer(x, y) end end, "example_mod")
answer = function() return 520, 380 end
check(near(B.distance(s, 520, 400), 20, 1e-9) and __qm_body_los(s, 520, 400) and seen[3] == 520 and seen[4] == 380, "a shape's point")
answer = function() return 520, 380, 7 end
check(__qm_body_dist(s, 520, 400) == 7, "a distance of its own")
answer = function() return false end
check(__qm_body_dist(s, 500, 300) == math.huge and __qm_body_los(s, 500, 300) == false, "out of reach")
answer = function() return nil end
check(B.distance(s, 500, 400) == 40, "nil: his radius")
local before = #said
answer = function() error("no") end
check(B.distance(s, 500, 400) == 40 and #B.shapes == 1 and #said == before + 1 and said[#said]:find("example_mod"), "one that fails goes")
B.shape(function() return "here" end)
check(B.distance(s, 500, 400) == 40 and #B.shapes == 1, "and one that answers nonsense")

-- Clicks and circles.
B.clear(s)
check(__qm_body_square(s, 1) == 488 and __qm_body_square(s, 2) == 288 and __qm_body_square(s, 3) == 25, "the game's square")
check(__qm_body_boxed(s, 490, 290, 510, 310) and __qm_body_boxed(s, 500, 300, 600, 400) and not __qm_body_boxed(s, 501, 300, 600, 400), "a box holds his middle")
B.set(s, { click = 80, ring = 3 })
check(__qm_body_square(s, 1) == 460 and __qm_body_square(s, 3) == 80 and __qm_body_boxed(s, 540, 290, 600, 310) and not __qm_body_boxed(s, 541, 290, 600, 310), "a bigger one, and a box that touches it")
check(__qm_body_ring(s, 1.5) == 4.5, "his circles")
B.set(s, { click = 0 })
check(__qm_body_square(s, 3) == 0 and not __qm_body_boxed(s, 0, 0, 1280, 720), "not to be clicked")

-- qm.toml's table, and a faction's.
B.clear(s)
B.load("example_mod", { sarge = { ring = 2 }, base = { ring = 3, side = "axis", class = { "gunner" } } })
B.load("example_army", { base = { ring = 5 } }, "allied")
check(B.get(sarge).ring == 2 and B.get(axis).ring == 1 and B.get(man("axis", nil, "gunner")).ring == 3 and B.get(s).ring == 5, "by unit, side and class")
done()
"#,
    );
}

/// fixed_gun: the game's hull gun in place of the turret, the turret's image pointing with the
/// hull; crew: whose place a gun needs manned; flame: puffs at who is in reach, its fuel; riders
/// die as their unit; a vehicle keeps its settings when the game changes its tag.
#[test]
fn vehicle_guns() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "vehicles_runtime.lua",
            "fire_runtime.lua",
        ],
        r#"
local roll = 50
function randNbr(n) return math.min(n, roll) end
love = { timer = { getTime = function() return 0 end }, graphics = {} }
player = { deployedVehicles = {}, deployedTroops = {}, particles = {}, topParticles = {}, deco = {}, fire = {}, gameType = 0 }
function standarize() end
function delayUpdate() end
grunt_dead, allied_dead = {}, {}
local gibs = 0
function fakeGib() gibs = gibs + 1 end
local left
function m10Explo(veh) left = #veh.passengers end
--RUNTIMES--
local V = QM.Vehicles
local function new(tag, more)
  local v = { tag = tag, faction = "allied", x = 500, y = 300, rotation = 0, turret = 1, bodyGun = 0, cannonAmmo = 90, turretSpeed = 1,
    pivotSpeed = 0.6, turretCurrentAngle = 2, secondTurret = 0, gunner = 1, driver = 1, health = 100, dead = 0,
    skill = 200, noFireTimer = 0, passengers = {} }
  for k, x in pairs(more or {}) do v[k] = x end
  player.deployedVehicles = { v }
  standarize(v)
  return v
end
V.set("m10", { fixed_gun = true, dismounts = { unit = "grunt", count = 4, gibs = 25 } })
local v = new("m10", { rotation = 0.5 })
check(v.turret == 0 and v.bodyGun == 1 and v.turretSpeed == 0, "the gun is the hull's")
v.rotation = 1
check(__qm_fixed_turret(v) and v.turretCurrentAngle == 1, "its turret is drawn as the hull points")
check(not __qm_fixed_turret(new("sherman")) and new("sherman").turret == 1, "another vehicle keeps its turret")
V.set("jeep", { fixed_gun = true })
check(new("jeep", { cannonAmmo = 0 }).turret == 1, "one with no main gun keeps its turret")
V.set("allied", { fixed_gun = true })
check(new("m20").turret == 1 and new("sherman").turret == 0, "of a side, those with a main gun in a turret: not the M20")
V.set("allied", { fixed_gun = false })

-- Riders: the game's code finds none of them; roll 50 of 100 leaves a body at 25, gibs at 100.
v = new("m10", { passengers = { 7 } })
check(#v.passengers == 5, "four and the player's own")
m10Explo(v, { x = 300, y = 300 })
check(left == 1 and #player.deco == 4 and player.deco[1].name == "grunt_dead" and gibs == 0, "four bodies of their unit")
V.set("m10", { dismounts = { unit = "base", count = 2, gibs = 100 } })
m10Explo(new("m10"), { x = 300, y = 300 })
check(gibs == 2 and #player.deco == 4, "gibs = 100: blown apart")
check(V.dismounts_of({ unit = "grunt", gibs = 200 }, "x").gibs == nil, "a percent")

-- crew.
local foe = { x = 500, y = 500, faction = "axis", health = 100, dead = 0, onFire = 0 }
player.deployedTroops = { foe }
local shots = 0
QM.Events.on("turret_fired", function() shots = shots + 1 end)
local function fires(crew, gunner, driver)
  V.set("weasel", { turrets = { { id = "mg", gun = { crew = crew, reload = 0.1 } } } })
  local w = new("weasel", { gunner = gunner, driver = driver, turret = 0, secondTurret = 0 })
  shots = 0
  for _ = 1, 10 do V.tick(0.1) end
  return shots > 0
end
check(fires(nil, 1, 0) and not fires(nil, 0, 1), "the gunner's unless set")
check(fires("driver", 0, 1) and not fires("driver", 1, 0), "the driver's")
check(fires("any", 0, 1) and fires("any", 1, 0) and not fires("any", 0, 0), "either's")
check(fires("none", 0, 0), "nobody's")
check(fires("cook", 1, 0) and not fires("cook", 0, 1), "a wrong word: the gunner's")

-- The game gives a Weasel with its crate another tag.
V.set("weasel", { turrets = { { id = "mg", gun = {} } }, deflect = 40 })
local b = new("weasel")
b.tag = "weaselBoxed"
check(#V.turrets(b) == 1 and V.deflect(b) == 40, "it keeps its settings")

-- flame.
V.set("sherman", { turrets = { { id = "f", offset = { 0, 70 }, targets = "soldiers",
  gun = { flame = { range = 200, cone = 20, width = 10, chance = 100 }, ammo = 5, burst = { 1, 1 }, reload = 0.1, damage = 5 } } } })
local s = new("sherman", { turret = 0, secondTurret = 0 })
foe.y = 700
for _ = 1, 10 do V.tick(0.1) end
check(foe.onFire == 0 and V.turrets(s)[1].ammo == 5, "out of reach: it saves its fuel")
foe.y = 500
V.tick(0.1)
check(foe.onFire == 1 and V.turrets(s)[1].ammo == 4, "in reach: he burns")
for _ = 1, 20 do V.tick(0.1) end
check(V.turrets(s)[1].ammo == 0, "until its fuel is out")
foe.onFire, foe.x, foe.y = 0, 650, 400
s = new("sherman", { turret = 0, secondTurret = 0 })
for _ = 1, 5 do V.tick(0.1) end
check(foe.onFire == 0, "it points ahead, so one beside it is safe")
done()
"#,
    );
}

/// A weapon's pose: its frames before the soldier's own, attack3 and attack4 falling back on
/// attack2 and attack1, and the weapon drawn ahead of him by its view, angle and scale.
#[test]
fn weapon_poses() {
    run(
        &[
            "events_runtime.lua",
            "weapons_runtime.lua",
            "art_runtime.lua",
        ],
        r#"
function randNbr(n) return 1 end
local function image(n) return { n = n, getWidth = function() return 40 end, getHeight = function() return 20 end } end
local got
love = { graphics = { draw = function(...) got = { ... } end } }
for _, n in ipairs({ "allied_idle", "allied_attack1", "allied_attack2", "allied_attack3", "allied_attack4", "allied_thrust_attack1", "allied_thrust_attack2", "top_pike", "side_pike", "side_stick", "top_m1", "side_m1" }) do _G[n] = image(n) end
player = {}
--RUNTIMES--
local W, A = QM.Weapons, QM.Art
local s = { tag = "allied", faction = "allied", spec = "rifle", weapon = { tag = "pike" }, state = "attack2", rotation = 0, x = 100, y = 100 }
__qm_pose_draw(s, side_pike, 1, 2, 3, 4, 5, 6, 7)
check(got[1] == side_pike and got[2] == 1 and got[8] == 7, "no pose: the game's own draw")
W.set("pike", { pose = { name = "thrust", attack2 = { view = "top", forward = 16, side = 4 }, attack1 = { view = "side", angle = 10, scale = 2 }, idle = { view = "none" }, parry = { view = "upside" }, bad = 3 } })
local b = W.get("pike").pose
check(b.bad == nil and b.parry and b.parry.view == nil, "wrong entries are left out")
for frame, want in pairs({ _attack1 = "allied_thrust_attack1", _attack2 = "allied_thrust_attack2", _attack3 = "allied_thrust_attack2", _attack4 = "allied_thrust_attack1", _idle = "allied_idle" }) do
  check(__qm_art(s, frame, true).n == want, frame .. ": " .. want)
end
check(__qm_art({ tag = "allied", faction = "allied", weapon = { tag = "m1" } }, "_attack1", true).n == "allied_attack1", "another weapon: his own")
__qm_pose_draw(s, side_pike, 100, 100, 9, 1, 1, 0, 0)
check(got[1] == top_pike and got[2] == 96 and got[3] == 116 and got[4] == 0 and got[7] == 20, "ahead of him and to his right, from above")
s.state = "attack1"
__qm_pose_draw(s, side_pike, 100, 100, 9, 1, 1, 0, 0)
check(got[1] == side_pike and math.abs(got[4] - math.rad(-80)) < 1e-9 and math.abs(got[5] - 1.4) < 1e-9, "from the side, turned and larger")
s.state, got = "idle", nil
__qm_pose_draw(s, top_pike, 100, 100, 9, 1, 1, 0, 0)
check(got == nil, "none: not drawn")
W.set("stick", { pose = { attack2 = { view = "top" } } })
s.weapon, s.state = { tag = "stick" }, "attack2"
__qm_pose_draw(s, side_stick, 100, 100, 9, 1, 1, 0, 0)
check(got[1] == side_stick, "no image from above: the other one")
check(__qm_art(s, "_attack2", true).n == "allied_attack2", "a pose with no name changes no frame")
done()
"#,
    );
}

/// morale_per_second: given up to his most, taken as the game takes morale; the enemy's momentum.
#[test]
fn steady_morale() {
    run(
        &["events_runtime.lua", "buffs_runtime.lua"],
        r#"
function randNbr(n) return n end
function buffUpdate() end
function moraleHit(d, n) if d.ranger ~= 1 then d.morale = d.morale - n end end
player = { deployedTroops = {} }
--RUNTIMES--
local B = QM.Buffs
local function man(side, more)
  local s = { faction = side, x = 0, y = 0, health = 100, dead = 0, morale = 50, maxMorale = 60, momentum = 50, buff = {} }
  for k, v in pairs(more or {}) do s[k] = v end
  player.deployedTroops[#player.deployedTroops + 1] = s
  return s
end
B.define("t:up", { time = "lasting", morale_per_second = 4 })
B.define("t:down", { time = "lasting", morale_per_second = -4 })
local up, down, ranger, foe, none = man("allied"), man("allied"), man("allied", { ranger = 1 }), man("axis"), man("allied")
B.give(up, "t:up") B.give(down, "t:down") B.give(ranger, "t:down") B.give(foe, "t:down")
B.hold_all()
check(up.morale == 54 and down.morale == 46, "given and taken")
check(ranger.morale == 50, "one the game takes none from keeps his")
check(foe.momentum == 46 and foe.morale == 50, "an enemy's is his momentum")
check(none.morale == 50, "without the buff, nothing")
for _ = 1, 5 do B.hold_all() end
check(up.morale == 60, "no more than his most")
up.morale = 75 B.hold_all()
check(up.morale == 75, "more than that from elsewhere is left")
done()
"#,
    );
}

/// [standard_issue]: under Standardization a soldier keeps what the faction calls standard and
/// his class's own; the rest becomes his class's issue; without the condition the game decides.
#[test]
fn standard_issue() {
    run(
        &["events_runtime.lua", "faction_runtime.lua"],
        r#"
love = {}
local foreign = { mp40 = true, svt40 = true, ppsh41 = true, mg42 = true, g43 = true }
function nonStandard(g) return foreign[g.tag] == true end
function weaponCreator(w, t) w.tag = t end
player = { bcModStandard = 1, deployedTroops = {} }
--RUNTIMES--
local R = __qm_factions_runtime
R.wrap_standard_issue({ replaces = "allied", classes = { rifle = { start_weapon = "svt40", unlocks = { "m1", "g43", "bar" } }, gunner = { unlocks = { "dp", "dt", "mg42" } } },
  standard_issue = { keep = { "ppsh41" }, default = "svt40", classes = { medic = "m3" } } })
local function with(spec, tag)
  local d = { spec = spec, weapon = { tag = tag } }
  player.deployedTroops = { d }
  local non = nonStandard(d.weapon)
  return d.weapon.tag .. (non and "!" or "")
end
check(with("rifle", "g43") == "g43" and with("gunner", "mg42") == "mg42", "what the class unlocks")
check(with("medic", "ppsh41") == "ppsh41", "what anyone keeps")
check(with("light", "mp40") == "svt40" and with("medic", "mp40") == "m3" and with("rifle", "mg42") == "svt40", "the class's issue, or the default")
check(with("medic", "springfield") == "m3", "the training rifle too")
check(with("light", "tommy") == "tommy", "a gun the game leaves stays")
check(with("intel", "mp40") == "mp40!", "intel: the game's own rule")
check(not __qm_keeps_springfield({ spec = "rifle" }), "the training Springfield goes")
function nonStandard(g) return foreign[g.tag] == true end
R.wrap_standard_issue({ replaces = "allied", classes = { sniper = { start_weapon = "springfield" }, scout = { unlocks = { "springfield" } } },
  standard_issue = { keep = {}, default = "m1", classes = { medic = "springfield" } } })
check(with("medic", "mp40") == "springfield" and with("sniper", "springfield") == "springfield", "a Springfield issued and kept")
check(__qm_keeps_springfield({ spec = "medic" }) and __qm_keeps_springfield({ spec = "sniper" })
  and __qm_keeps_springfield({ spec = "scout" }) and not __qm_keeps_springfield({ spec = "rifle" }), "by class")
player.bcModStandard = 0
check(with("light", "mp40") == "mp40!", "no condition: the game's answer")
done()
"#,
    );
}

/// The game's menus shared by mods: the last in the load order draws a page, one that passes or
/// fails leaves it to the next and then to the game, and a click finds only what was drawn.
#[test]
fn ui_pages() {
    run(
        &["ui_runtime.lua"],
        r#"
unpack = unpack or table.unpack
local depth, mx, my = 0, 0, 0
local font = { getWidth = function(_, s) return #s * 10 end, getHeight = function() return 20 end, getWrap = function(_, s) return 0, { s } end }
love = { mouse = { getPosition = function() return mx, my end, getX = function() return mx end },
  graphics = setmetatable({ push = function() depth = depth + 1 end, pop = function() depth = depth - 1 end,
    getStackDepth = function() return depth end }, { __index = function() return function() end end }) }
local said = {}
QM = { Log = { warn = function(_, text) said[#said + 1] = text end } }
package.loaded["qm"] = { about = "return { mods = { { id = 'early' }, { id = 'late' } } }" }
package.loaded["includes/trenchUI"] = { font = function() return font end, panel = function() end, button = function() end }
Button = { new = function(x, y, w, h, id) return { X = x, Y = y, width = w, height = h, label = id } end }
buttons, menuPage, player = {}, 2, { gameState = 1 }
local drawn, got = {}, {}
MemorialView = { reading = function() return false end, open = function() end }
MainMenu = { active = function() return false end, buttons = function() end }
function drawState1() drawn[#drawn + 1] = "game" end
function buttonUpdateMenu() buttons = { { label = "games_own" } } end
love.mousepressed = function(x, y) got[#got + 1] = "press " .. x end
love.mousereleased = function(x, y) got[#got + 1] = "release " .. x end
love.keypressed = function(k) got[#got + 1] = k end
--RUNTIMES--
local U = QM.UI
local before = drawState1
U.start()
check(drawState1 == before and not U.installed, "nothing registered, nothing wrapped")
local function frame() drawn = {} drawState1() buttonUpdateMenu(0) return table.concat(drawn, " ") end
local function click(x, y) mx, my, got = x, y, {} love.mousepressed(x, y, 1) love.mousereleased(x, y, 1) end

local ran = 0
U.replace("late", "career", function(below) drawn[#drawn + 1] = "late" below() U.hit(0, 0, 50, 50, { run = function() ran = ran + 1 end }) end)
check(U.installed and U.screen() == "career", "wrapped with the first one")
check(frame() == "late game", "below is the game's")
check(#buttons == 2 and buttons[1].label == "games_own", "its buttons and the game's")
U.replace("early", { "career", "squad" }, function() drawn[#drawn + 1] = "early" U.hit(100, 0, 50, 50, { id = "menu_back" }) end)
check(U.drawn_by("career") == "late", "the load order counts, not when it was registered")
check(frame() == "late early", "below is the next mod's")
check(#buttons == 2 and buttons[1].label == "menu_back", "their buttons only")
click(10, 10)
check(ran == 1 and #got == 0, "a click runs, and the game sees none of it")
click(300, 300)
check(ran == 1 and got[1] == "press 300" and got[2] == "release 300", "elsewhere the game does")
love.mousepressed(10, 10, 1) love.mousereleased(300, 300, 1)
check(ran == 1, "let go beside it, nothing")

menuPage = 3
check(frame() == "early", "another page")
click(10, 10)
check(ran == 1, "a button of a page that is gone is gone")
U.replace("late", "squad", function() return false end)
check(frame() == "early" and #said == 0, "one that passes")
U.replace("late", "squad", function() U.hit(0, 0, 9, 9, { id = "bad" }) love.graphics.push() error("made to fail") end, { key = function() return true end })
check(frame() == "early" and #said == 1 and depth == 0, "one that fails is left out, its graphics state too")
check(buttons[1].label == "menu_back" and #buttons == 1, "and its buttons")
got = {} love.keypressed("k")
check(got[1] == "k", "and its keys")
frame()
check(#said == 1, "said once")
U.replace("late", "squad", function() end, { key = function(k) return k == "k" end, press = function(x, y) return x + 1, y end })
frame() got = {} love.keypressed("k") love.keypressed("j")
check(#got == 1 and got[1] == "j", "a key it takes")
love.mousepressed(5, 5, 1)
check(got[2] == "press 6", "a press told to the game elsewhere")

U.over("early", "*", function(page) drawn[#drawn + 1] = "over " .. page end)
menuPage = 12
check(frame() == "game over credits", "on top of the game's page")
check(not U.draw_part("letter", 1), "no part")
U.part("early", "letter", function(s) drawn[#drawn + 1] = "paper" return s == 1 end)
check(U.draw_part("letter", 1) and not U.draw_part("letter", 2), "a part, unless it passes")
player.gameState = 0
check(U.screen() == nil and frame() == "game", "a battle has no page")
done()
"#,
    );
}
