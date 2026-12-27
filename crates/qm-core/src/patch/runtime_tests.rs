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
pub(super) fn run(runtimes: &[&str], body: &str) {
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
-- With own_size, at its file's pixel size, centred in the unit's frame's box.
local function box(w, h) return { getWidth = function() return w end, getHeight = function() return h end } end
local set, place = {}, {}
QM.Sprites = {
  rawSize = function(img) return img:getWidth(), img:getHeight() end,
  setSize = function(img, w, h) set[img] = w .. "x" .. h end,
  setTransform = function(img, t) place[img] = t end,
}
local zook, long = allied_bazooka, box(68, 200)
allied_bazooka = box(100, 100)
local own = A.class_look("officer", { images = { bazooka = long }, own_size = true })
local at = place[long]
check(sized[own .. "_bazooka"] == nil and set[long] == "100x100", "an own_size look keeps the unit's frame's box")
check(at and at.draw_size[1] == 68 and at.draw_size[2] == 200 and at.offset[1] == 16 and at.offset[2] == -50,
  "and is drawn at its file's size about the box's middle")
allied_bazooka, QM.Sprites = zook, nil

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

-- An explosion based on any of the game's has its numbers and sound; short names mean its tags.
local shell = QM.Explosions.register({ id = "t:shell", based_on = "pakExplosion", atDamage = 175 })
check(shell.atDamage == 175 and shell.fragRadius == 25 and shell.sound == "pakExploSound", "the anti-tank gun's, but for what it sets")
check(G.register({ id = "t:short", sprite = "frag", explosion = "frag" }).explosion == "mineExplosion", "a short name is the game's tag")
check(G.register({ id = "t:own", sprite = "frag", explosion = "t:shell" }).explosion == "t:shell", "an own one stays")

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
check(#A.list() == 0 and #booms == 1 and booms[1].e == "mineExplosion", "it goes off as its explosion: " .. tostring(booms[1] and booms[1].e))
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

-- Snow: true is snowy ground, snow falling anywhere and no grass or mud patches; "patchy"
-- keeps the patches and mud; false is the plain ground where the step's would be snowy.
QM.Sprites = { matchSize = function() end }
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
for _, pose in ipairs({ "allied_observe", "allied_aim", "volksgrenadier_aim" }) do _G[pose] = {} end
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
check(not AI.state(a2, "kneel") and not AI.state(a2, "point"), "a pose of the game's only")
local warned = {}
QM.Log = { warn = function(_, text) warned[#warned + 1] = text end }
check(not AI.state(x1, "analyze") and not AI.state(x1, "analyze") and x1.state ~= "analyze", "none he has no picture for")
check(#warned == 1 and warned[1]:find("volksgrenadier_analyze", 1, true), "told once, with the picture: " .. tostring(warned[1]))
QM.Log = nil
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
buttoned, justClicked = 0, 0
skillClick(4)
check(buttoned == 1 and justClicked == 1, "the click is the button's, not an order to the spot under it")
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
player.gameState, player.missionTime = 0, 90
QM.Events.tick()
check(R.get(a, "stamina") == 7, "a loaded battle keeps its amounts")
done()
"##,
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
-- One that spawns another on its own list as it ends: no gap, the new ones after the rest.
P.register("example_ember_dies", { setup = function(q) q.lifeSpan = 0.05 end,
  on_death = function(q) P.spawn("example_ash", q.x, 9, 0) end })
P.spawn("example_ember_dies", 1, 1, 0)
local between = P.spawn("example_ash", 2, 1, 0)
P.spawn("example_ember_dies", 3, 1, 0)
particleUpdate(0.1)
do
  local n, l = 0, P.list()
  for _ in pairs(l) do n = n + 1 end
  check(n == 3 and #l == 3 and l[1] == between and l[2].x == 1 and l[3].x == 3, "no gap in the list: " .. n)
  for i = #l, 1, -1 do table.remove(l) end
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

/// QM.Soldiers: each new soldier gets his unit's numbers once, a hurt one stays as hurt, and a
/// corpse is left alone.
#[test]
fn soldiers() {
    run(
        &[
            "events_runtime.lua",
            "ai_runtime.lua",
            "soldiers_runtime.lua",
        ],
        r#"
player = { deployedTroops = {} }
function weaponCreator(gun, tag) gun.tag = tag end
--RUNTIMES--
local arrive
QM.Events.on = function(name, fn) arrive = fn end
local function man(side, tag, health, most)
  return { faction = side, tag = tag or side, health = health or most or 50, maxHealth = most or 50, skill = 10, speed = 85, morale = 50, maxMorale = 100, weapon = { tag = "k98" } }
end
QM.Soldiers.load("example_mod", {
  base = { stats = { health = 200, morale = 120 }, side = "axis" },
  ss = { scale = { health = 2, speed = 0.5 }, add = { skill = -30, health = 10 }, weapon = "mp40" },
})
local plain, ss, over, crew, ours, dead = man("axis"), man("axis", "ss"), man("axis", "ss", 140, 95), man("axis", nil, 25, 50), man("allied"), man("axis")
for _, d in ipairs({ plain, ss, over, ours }) do arrive(d, "soldier") end
arrive(crew, "crew") arrive(dead, "corpse")
check(plain.health == 200 and plain.maxHealth == 200 and plain.morale == 120 and plain.maxMorale == 120 and plain.skill == 10, "the number itself")
check(ss.health == 110 and ss.maxHealth == 110 and ss.speed == 42.5 and ss.skill == 0 and ss.weapon.tag == "mp40", "times and on top, not below 0")
check(over.maxHealth == 200 and over.health == 245, "above his most by as much")
check(crew.health == 100 and crew.maxHealth == 200, "as hurt as he was")
check(ours.health == 50 and dead.health == 50, "nobody else")
QM.Soldiers.load("other_mod", { base = { add = { health = 5 } } })
local both = man("axis") arrive(both, "soldier")
check(both.health == 205, "two mods, one after the other")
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

/// Game modes of a mod: the profile put in play and taken back, a battle started from its table and
/// refused with a wrong one, its end and what follows it between two frames, and the menu's cards.
#[test]
fn game_modes() {
    run(
        &[
            "events_runtime.lua",
            "save_runtime.lua",
            "where_runtime.lua",
            "ui_runtime.lua",
            "modes_runtime.lua",
        ],
        r#"
love = { graphics = {}, audio = { stop = function() end }, mouse = { getPosition = function() return 0, 0 end } }
function randNbr(n) return 1 end
local function nothing() end
for _, name in ipairs({ "updateProfile", "bcReset", "setNewBc", "assignNextPerk", "soldierBcReset", "pause_optionButton", "checkRibCondition",
  "mobilityCheck", "giveXp", "drawState1", "buttonUpdate", "postMissionAdmin" }) do _G[name] = nothing end
function sectorTell2() return "HEDGEROWS" end
function progressTell() return "1/20" end
function nextLevel() return 1e9 end
MainMenu = { buttons = nothing }
local function man(name) return { name = name, id = name, faction = "allied", playerControlled = 1, health = 100, maxHealth = 100, dead = 0, x = 300, y = 300, weapon = {} } end
function createAlliedSoldier(s) for k, v in pairs(man("recruit")) do s[k] = v end end
function newProfile()
  local p = player
  p.gameType, p.gameState, p.gainz, p.bc, p.deployedTroops, p.deployedVehicles, p.experience, p.rank, p.kills, p.ribs = 0, 0, 1, {}, {}, {}, 0, 1, 0, {}
  for i = 1, 6 do p.deployedTroops[i] = man("man " .. i) end
end
function mapReset() end
local went = 0
function menu_goButton() went = went + 1 player.gameState, menuPage = 0, 0 if player.ui_gameStarted == 0 then player.missionTime, player.killStart, player.ui_gameStarted = 0, player.kills, 1 end end
local files, reads = {}, 0
ProfileStore = {
  save = function(slot, p) files[__qm_mode_slot_of(p, slot)] = p return true end,
  load = function(slot) reads = reads + 1 return files[slot] end,
  exists = function(slot) return files[slot] ~= nil end,
}
home = { gameType = 0, gameState = 1, gainz = 12, deployedTroops = {} }
player = home
menuPage = 1
buttons = {}
--RUNTIMES--
QM.Conditions = { GAME_NUMBER = { rainy_day = 4 }, number = function(id) return id == "example_mod:fog" and 100001 or nil end }
QM.Campaign = { BUILDERS = { ruined = { "createRuined", 48 } }, install = nothing }
QM.Maps = { find = function(name) return name == "town" and { id = "example_mod:town" } or nil end, install = nothing }
QM.Waves = { install = nothing }
QM.UI.frame, QM.UI.panel, QM.UI.paragraph, QM.UI.text, QM.UI.row, QM.UI.button = nothing, nothing, function() return 0 end, nothing, nothing, nothing
local said = {}
QM.Log = { warn = function(area, text) said[#said + 1] = text end }
local function told(text) for _, t in ipairs(said) do if t:find(text, 1, true) then return true end end return false end
local M, events = QM.Mode, {}
local tick = QM.Events.tick
QM.Camera = { _feature = function() return false end }
check(M.define("example_mod:a", { name = "A" }) == false and told("needs \"game_modes\"") and M.open("example_mod:a") == false, "without its feature there is no mode")
QM.Camera._feature = function(name) return name == "game_modes" end
check(M.name() == "campaign" and QM.Where.campaign(), "the Campaign")
for _, e in ipairs({ "battle_start", "battle_end", "battle_won", "battle_lost", "mode_result", "game_loaded" }) do
  QM.Events.on(e, function(a) events[#events + 1] = e .. (type(a) == "string" and ":" .. a or "") end, "t")
end

-- Definitions.
check(M.define("Bad", {}) == false and M.define("example_mod:a", { colour = 1 }) == false and M.define("example_mod:a", { card = "side" }) == false, "wrong ones")
check(told("not Bad") and told("no key colour") and told("not side") and #M.list() == 0 and QM.Events.tick == tick, "are told of, and nothing is in place yet")
M.load("example_mod", { { id = "a", name = "A", length = 3, days = 3, battle = { map = "ruined", conditions = { "rainy_day" } } } })
check(QM.Events.tick ~= tick, "now it is")
local results, answer = {}, nil
M.define("example_mod:a", { name = "Ours", finished = function(r, run) results[#results + 1] = r results.run = run local a = answer answer = nil return a end })
check(M.key_of("example_mod:a", "name") == "Ours" and M.key_of("example_mod:a", "length") == 3, "Lua's keys over qm.toml's")
M.define("example_mod:a", { name = false })
check(M.key_of("example_mod:a", "name") == "A", "and given back")

-- The save's name, for the game's store.
check(__qm_mode_slot("saveMode_example_mod.a.lua") and not __qm_mode_slot("saveMNB4.lua") and not __qm_mode_slot("saveMode_../a.lua"), "a mode's file and no other")
check(__qm_mode_slot_of(home, "saveMNB3.lua") == "saveMNB3.lua" and __qm_mode_home(home) == home, "the player's profile keeps its own")

-- In.
QM.Events.tick()
check(M.start({}) == false and told("open a mode first"), "no battle outside a mode")
check(M.open("example_mod:a") and player ~= home and M.name() == "example_mod:a" and menuPage == M.PAGE and QM.UI.screen() == "mode", "open")
check(not QM.Where.campaign() and QM.Where._campaign_rules(), "not the Campaign, but on its machinery")
check(QM.Where.check({ modes = { "example_mod:a" } }) and not QM.Where.check({ modes = { "campaign" } }) and not QM.Where.check({ steps = { 1, 333 } }), "where blocks")
check(__qm_mode_slot_of(player, "saveMNB3.lua") == "saveMode_example_mod.a.lua" and __qm_mode_home(player) == home, "its own file, the player's settings")
QM.Save.set("example_mod", "n", 1)

-- Wrong battles.
for _, b in ipairs({ { map = "nowhere" }, { conditions = { "wind" } }, { conditions = { 1, 2, 3, 4 } }, { squad = "all" }, { step = 1 }, { enemies = 1 }, { height = 900 }, { data = { print } } }) do
  check(M.start(b) == false and went == 0 and player.gameState == 1, "a wrong battle does not start")
end

-- A battle, ended by an event's handler: the next frame sees its end, the page follows.
check(M.start({ conditions = { "rainy_day", "example_mod:fog" }, data = { stage = 1 }, far_edge = false }) and went == 1, "it starts")
check(player.bc[1].id == 4 and player.bc[2].id == 100001 and player.bc[3].id == 0 and player.gainz == 2, "its conditions and step")
check(M.off("far_edge") and not M.off("retreat") and M.battle().data.stage == 1 and M.battle().roster == nil, "its table")
events = {}
QM.Events.tick()
check(table.concat(events, " ") == "game_loaded:saveMode_example_mod.a.lua battle_start", "battle_start: " .. table.concat(events, " "))
player.kills, player.missionTime = 7, 90
player.deployedTroops[1].health, player.deployedTroops[1].dead = 0, 1
player.deployedTroops[2].health = 5
table.remove(player.deployedTroops, 3)
events = {}
QM.Events.after(0, function() M.finish("won", "x") end)
QM.Events.tick()
check(player.gameState == 0 and #results == 0, "not in the frame it is asked in")
QM.Events.tick()
check(table.concat(events, " ") == "battle_won:mod battle_end mode_result", "its end: " .. table.concat(events, " "))
local r = results[1]
check(r.outcome == "won" and r.why == "mod" and r.data == "x" and r.kills == 7 and r.time == 90 and r.battle.data.stage == 1, "the result")
check(#r.lived == 3 and #r.down == 1 and #r.died == 2 and r.died[2].name == "man 3", "who lived, is down, and died, the one without a body too")
check(player.gameState == 1 and menuPage == M.PAGE and M.battle() == nil and results.run.battle == 2 and results.run.day == 2, "the page, and the run goes on")

-- One battle after the other, in one frame.
M.start() QM.Events.tick()
answer = { battle = { squad = { player.deployedTroops[1] }, data = { stage = 2 } } }
events = {}
M.finish("ended") QM.Events.tick()
check(player.gameState == 0 and went == 3 and M.battle().data.stage == 2 and #player.deployedTroops == 1, "the second runs at once, with its squad")
QM.Events.tick()
check(table.concat(events, " ") == "battle_end mode_result battle_start", "an end and a start, neither won nor lost: " .. table.concat(events, " "))
check(M.leave() == false and M.start({}) == false, "no way out of a battle but its end")

-- Left, and gone on with; the game's own end; the days are over.
check(pause_optionButton() == true and player.gameState == 1 and M.battle() ~= nil, "left")
QM.Events.tick()
check(M.resume() and went == 4 and player.gameState == 0, "gone on with")
player.ui_sack = 1
postMissionAdmin() menuPage = 5
QM.Events.tick()
check(results[3].why == "retreated" and results[3].outcome == "left" and results.run.over == "lost" and menuPage == M.PAGE, "the retreat, on the last day")

-- A new run keeps what the mod keeps.
local before
M.define("example_mod:a", { new_run = function(kept) before = kept.n end })
check(M.restart() and before == 1 and QM.Save.get("example_mod", "n") == nil and M.run().battle == 1 and not M.run().over, "a new run")
M.define("example_mod:a", { finished = function() error("made to fail") end })
M.start() M.finish("lost") QM.Events.tick() QM.Events.tick()
check(told("made to fail") and menuPage == M.PAGE and M.run().last.outcome == "lost", "a function that fails stops nothing")

-- Out: the player's own profile, and the word on the card.
M.word("NIGHT 2")
check(M.leave() and player == home and menuPage == 1 and home.qmMode == nil and M.name() == "campaign", "home")
check(files["saveMNB3.lua"] == nil and files["saveMode_example_mod.a.lua"] ~= nil, "only the mode's file was written")
check(M.cards()[1].word == "NIGHT 2" and M.cards()[1].name == "A", "its card")

-- The main menu's cards.
package.loaded["includes/trenchUI"] = { font = function(size) return { getWidth = function(_, s) return #s * size / 2 end, getWrap = function(_, s, w) return w, { s } end } end }
local list = {}
for i, id in ipairs({ "campaign", "classic", "mazocore", "trench" }) do list[i] = { id = "menu_" .. id, title = id:upper(), image = {}, x = 38 + (i - 1) * 306, w = 286 } end
__qm_mode_cards(list)
QM.Events.tick()
check(#list == 5 and list[5].id == "menu_qmmode_example_mod_a" and list[1].w == 229 and list[5].x + list[5].w <= 1242, "a fifth card")
M.define("example_mod:b", { card = "classic" }) QM.Events.tick()
check(#list == 5 and list[2].id == "menu_qmmode_example_mod_b" and #M.operations() == 3 and M.operations()[3].id == "menu_classic", "in the place of Classic's, which the Mods page has")
for i = 1, 5 do M.define("example_mod:c" .. i, {}) end QM.Events.tick()
check(#list == 6 and #M.operations() == 8, "six at most")
for _, id in ipairs(M.list()) do M.remove(id) end QM.Events.tick()
check(#list == 4 and list[1].w == 286 and list[2].id == "menu_classic" and list[4].x == 956, "and the game's four again")
done()
"#,
    );
}

/// QM.Hud with a stand-in for the screen: rows that wrap, menus, prices, cooldowns and uses, a
/// target step, portraits, the ground, panels that stop the battle, hidden pieces, what fails,
/// and all of it gone with its owner.
#[test]
fn hud() {
    run(
        &[
            "events_runtime.lua",
            "data_runtime.lua",
            "ordnance_runtime.lua",
            "abilities_runtime.lua",
            "where_runtime.lua",
            "camera_runtime.lua",
            "resources_runtime.lua",
            "ui_runtime.lua",
            "hud_runtime.lua",
        ],
        r#"
randNbr = function(n) return n end
package.loaded.qm = { features = ",hud," }
local px, py, time, drawn, game = 0, 0, 0, {}, {}
local font = { getWidth = function(_, s) return #s * 6 end, getHeight = function() return 12 end, getWrap = function(_, s) return 60, { s } end }
local plain = { getStackDepth = function() return 1 end, getFont = function() return font end, print = function(s) drawn[tostring(s)] = true end }
love = { graphics = setmetatable({}, { __index = function(_, k) return plain[k] or function() end end }),
  keyboard = { isDown = function() return false end }, timer = { getTime = function() return time end },
  mouse = { getPosition = function() return px, py end, getX = function() return px end, getY = function() return py end } }
for _, n in ipairs({ "mousepressed", "mousereleased", "keypressed", "wheelmoved" }) do love[n] = function(a, _, b) game[#game + 1] = n .. " " .. tostring(b or a) end end
package.loaded["includes/trenchUI"] = { font = function() return font end, panel = function() end, button = function() end }
Button = { new = function(x, y, w, h, l) return { X = x, Y = y, width = w, height = h, label = l, status = "active", mouseOver = true } end }
buttons, pause, mousePrompt, mousePromptLock, menuPage, showFaces, selecting = {}, 0, 0, 0, 0, 1, false
local said, ran, lines, maps = {}, 0, {}, 0
function anounceStuff(s) said[#said + 1] = s end
function floatyText(_, text) lines[#lines + 1] = text end
function displayMiniMap() maps = maps + 1 end
function screenControl() end
function iconClick() end
function buttonEngine() __qm_hud_buttons() end
function runTime0() ran = ran + 1 end
function drawState0() __qm_draw_map() __qm_hud() end
player = { gameState = 0, gameType = 0, landed = 1, endLine = 12600, screenx = 0, screeny = 0, masterScreenx = 0, masterScreeny = 0, missionTime = 0,
  skill = {}, deployedVehicles = {}, deployedTroops = {
    { id = 1, x = 300, y = 400, faction = "allied", playerControlled = 1, health = 100, maxHealth = 100, dead = 0, selected = true },
    { id = 2, x = 700, y = 300, faction = "axis", health = 100, dead = 0, flagged = 0 } } }
QM = { Log = { warn = function(_, m) said[#said + 1] = m end } }
--RUNTIMES--
local H, E = QM.Hud, QM.Events
QM.Resources.define("supplies", { scope = "commander", max = 10, start = 5 })
local function frame() buttonEngine() drawState0() end
local function click(x, y, b) px, py = x, y frame() love.mousepressed(x, y, b or 1) love.mousereleased(x, y, b or 1) time = time + 1 frame() end
local function last(what, want) check(said[#said] ~= nil and said[#said]:find(want, 1, true), what .. ": " .. tostring(said[#said])) end

-- From qm.toml: names get the mod's, and the default row fills from the right.
QM.Data.apply("a", { hud = { hide = { "faces", "minimap" }, where = { modes = { "campaign" } }, lines = { hide = { "jam", "glancing" } },
  rows = { side = { x = 40, y = 100, width = 100, align = "left", size = { 40, 20 }, gap = 10 } },
  buttons = { { id = "one", label = "One", cost = { supplies = 2 }, cooldown = 30, uses = 2, event = "a:one" }, { id = "menu", label = "Menu", opens = "m" },
    { id = "in", label = "In", menu = "m", event = "a:in" }, { id = "s1", label = "S1", row = "side" }, { id = "s2", label = "S2", row = "side" }, { id = "s3", label = "S3", row = "side" } } } })
E.emit("battle_start")
local heard = {}
E.on("a:one", function(_, id) heard[#heard + 1] = id end)
E.on("a:in", function(_, id) heard[#heard + 1] = id end)
click(1184 - 10, 614)
check(heard[1] == "a:one" and #game == 0, "a click, and none of it for the game")
check(QM.Resources.get(nil, "supplies") == 3 and H.state("a:one").used == 1 and H.state("a:one").cooldown == 30, "paid, counted and cooling")
click(1174, 614) check(#heard == 1, "not before it is ready")
runTime0(31) click(1174, 614) check(#heard == 2, "ready again")
runTime0(31) click(1174, 614) check(#heard == 2, "no uses left") last("why", "None left this battle")
H.state("a:one").used = 0 QM.Resources.set(nil, "supplies", 1) click(1174, 614) check(#heard == 2, "too dear") last("why", "supplies too low")
click(1184 - 60, 614) click(1174, 614) check(heard[3] == "a:in", "in the menu")
click(1184 - 60, 614) click(1184 - 60, 614) love.keypressed("backspace") frame() check(game[#game] == "keypressed backspace", "the game hears Backspace")
local n = #heard click(1174, 614) check(#heard == n, "and the menu is closed: the first button is there")
-- Two to a line of 100, the third above or below: the row is in the upper half.
local V = {} for _, b in ipairs({ "s1", "s2", "s3" }) do H.button("a:" .. b, { on_click = function(_, id) V[#V + 1] = id end }) end
click(45, 105) click(95, 105) click(45, 135) check(table.concat(V, " ") == "a:s1 a:s2 a:s3", "a row that wraps: " .. table.concat(V, " "))

-- The game's pieces.
local function has(label) for _, b in ipairs(buttons) do if b.label == label then return true end end end
px, py = 600, 300 buttons = { Button.new(0, 0, 1, 1, "icon_1"), Button.new(0, 0, 1, 1, "miniMap"), Button.new(0, 0, 1, 1, "troop_1") } buttonEngine()
check(has("troop_1") and not has("icon_1") and not has("miniMap") and #buttons == 1, "their buttons are out")
displayMiniMap() check(maps == 0 and not __qm_hud_keys() and H.hidden("faces"), "and their drawing and keys")
player.gameType = 1 player.mnb2SubGame = 0 buttonEngine() displayMiniMap() check(maps == 1 and __qm_hud_keys(), "in the Campaign only") player.gameType = 0
check(H.hide("a", "face") and said[#said]:find("no piece face"), "a wrong piece is named")
px, py = 1174, 614 frame() buttons = { Button.new(0, 0, 1, 1, "troop_1") } buttonEngine() check(#buttons == 1 and buttons[1].label == "qm_hud", "nothing under a button lights up")

-- Lines.
jamTxt = "jam" floatyText({}, "jam") floatyText({}, "a glancing blow") floatyText({}, "bleeding")
check(#lines == 1 and lines[1] == "bleeding", "lines left out")
H.lines("b", function(t, who) if who.quiet then return false end return t .. "!" end) floatyText({ quiet = true }, "bleeding") floatyText({}, "bleeding") check(#lines == 2 and lines[2] == "bleeding!", "by a function")
H.lines("b", function() error("bad") end) floatyText({}, "bleeding") floatyText({}, "bleeding") check(#lines == 4, "one that fails goes") last("said", "b:lines: fn failed")

-- A target.
local got = {}
H.button("b:mark", { label = "Mark", order = -1, target = { kind = "soldier", side = "axis", reach = 650 }, on_click = function(t) got[#got + 1] = t.soldier.id end })
click(1174, 614) check(mousePrompt > 9000, "asked for with a number of its own")
click(700, 300) check(#got == 0, "not one nobody has seen") last("why", "No one there")
player.deployedTroops[2].flagged = 10 click(705, 300) check(got[1] == 2 and mousePrompt == 0, "taken")
click(1174, 614) player.deployedTroops[2].x = 1100 click(1100, 300) check(#got == 1, "out of reach") last("why", "Too far")
click(900, 300, 2) check(mousePrompt == 0 and #game == 1, "a right click calls it off")
click(1174, 614) mousePrompt = 12 frame() mousePrompt = 0 click(900, 300) check(#got == 1, "so does an order of the game's")
check(H.aim("b", "tank", print) == false and H.button("b:x", { target = "tank" }) == false, "a wrong target")

-- Portraits.
local folk, did = { { name = "A" }, { name = "B" }, { name = "C" } }, {}
H.portraits("b:folk", { items = folk, on_click = function(i) did[#did + 1] = i.name end, on_double_click = function(i) did[#did + 1] = i.name .. i.name end,
  on_right_click = function(i) did[#did + 1] = "right " .. i.name end, on_reorder = function(i, a, b) did[#did + 1] = i.name .. a .. b end })
click(70, 670) click(120, 670) time = time - 1 click(120, 670) click(170, 670, 2)
check(table.concat(did, " ") == "A B BB right C", "clicks: " .. table.concat(did, " "))
love.mousepressed(70, 670, 1) px = 70 love.mousepressed(70, 670, 1) px = 180 frame() love.mousereleased(180, 670, 1) check(did[#did] == "A13", "dragged to the end: " .. did[#did])

-- The map: a thing to click, then the ground, then the game.
game = {}
local talked
H.clickable("b:man", { at = player.deployedTroops[1], text = "Talk", on_click = function(s) talked = s.id end })
H.ground("b", { on_click = function(g) got.g = g return g.button == 1 end, on_drag = function(g) got.d = g end })
click(305, 400) check(talked == 1 and #game == 0 and drawn.Talk, "a soldier clicked, with a word over him")
click(500, 300) check(got.g.x == 500 and table.concat(game, ",") == "mousepressed 1", "a click kept: the game never sees it end")
click(500, 300, 2) check(#game == 3, "one left to the game")
px, py = 500, 300 love.mousepressed(500, 300, 1) px, py = 600, 350 frame() love.mousereleased(600, 350, 1) check(got.d.x0 == 500 and got.d.y == 350 and #game == 5, "a drag")

-- A panel that stops the battle.
local shut, pressed = 0, 0
H.panel("b:p", { w = 200, h = 100, title = "P", pause = true, on_close = function() shut = shut + 1 end, wheel = function(d) got.w = d end,
  draw = function(x, y) QM.UI.button("GO", x, y, 50, 20, { run = function() pressed = pressed + 1 end }) end })
check(H.open("b:p", 1) and H.is_open("b:p"), "opened")
ran = 0 runTime0(1) check(ran == 0, "the battle waits")
game = {} click(540 + 14 + 5, 310 + 34 + 12 + 5) click(20, 300) check(pressed == 1 and #game == 0, "its button; nothing beside it")
px, py = 560, 320 frame() love.wheelmoved(0, 1) check(got.w == 1 and #game == 0, "the wheel")
love.keypressed("escape") check(shut == 1 and #game == 0 and not H.is_open("b:p"), "Esc closes it")
runTime0(1) check(ran == 1, "and it goes on")
H.panel("b:p", { draw = function() error("bad") end }) H.open("b:p") frame() check(not H.is_open("b:p"), "one that fails goes") last("said", "panel b:p failed")
H.button("b:bad", { label = "Bad", shown_if = function() error("bad") end }) frame() last("said", "b:bad: shown_if failed")

-- Gone with its owner, and with the battle.
H.off("b") game = {} click(305, 400) click(70, 670) check(#game == 4, "b's things are gone")
H.hide("c", "abilities") frame() check(H._top == 664 and H.press("a:s1"), "a's are not, and its row is at the bottom without the game's abilities")
H.state("a:one").cooldown = 30 player.missionTime = 60 E.emit("battle_start") check(H.state("a:one").cooldown == 30, "a battle from a save keeps its cooldowns")
player.missionTime = 0 E.emit("battle_start") check(H.state("a:one").cooldown == 0, "a new one has none")
player.gameState = 1 E.emit("battle_end") game = {} love.mousepressed(1174, 670, 1) check(#game == 1, "the menus get every click")
done()
"#,
    );
}

/// QM.Scenes without the game: conditions and actions, the stack and what the save holds of it, a
/// price, and the way round walls and a shut gate.
#[test]
fn scenes() {
    run(
        &[
            "events_runtime.lua",
            "scenes_runtime.lua",
            "scenes_map_runtime.lua",
        ],
        r#"
unpack = unpack or table.unpack
local said, heard = {}, {}
love = { graphics = {}, audio = {}, math = math, mouse = {}, keyboard = {} }
QM = { Log = { warn = function(_, text) said[#said + 1] = text end },
  Obstacles = { at = function() return {} end },
  Camera = { height = function() return 720 end } }
local money = 10
QM.Resources = { find = function() return { label = "coins" } end,
  can = function(_, cost) return money >= cost.coins end,
  spend = function(_, cost) money = money - cost.coins return true end,
  give = function(_, _, n) money = money + n return money end }
player, menuPage = { gameState = 1, gameType = 0, option_music = 0 }, 2
--RUNTIMES--
local S = QM.Scenes
check(not S.installed, "nothing wrapped without a scene")
QM.Events.on("scene_opened", function(id, how) heard[#heard + 1] = how.kind .. " " .. id end, "t")

-- Conditions and flags.
function yes() return true end
Mod = { no = function() return false end }
check(S.holds(nil, "m") and S.holds("!key", "m") and not S.holds("key", "m"), "a flag that is not set")
S.flag("m", "key", true)
check(S.holds({ "key", "yes()", "!Mod.no()" }, "m") and not S.holds({ "key", "Mod.no()" }, "m"), "all of a list")
check(not S.holds("key", "other"), "another mod's flags are its own")
S.flag("m", "key", nil)
check(not S.holds("key", "m"), "taken away")
check(not S.holds("gone()", "m") and #said == 1 and said[1]:find("no function gone", 1, true), "a function that is not there, said once")

-- The stack, and the save.
local told = {}
S.define("m:one", { size = { 2000, 1000 }, enter = function(s, how) told[#told + 1] = "in " .. how.kind end, leave = function() told[#told + 1] = "out" end,
  spots = { { id = "a", at = { 100, 100 }, r = 50 }, { id = "b", box = { 0, 0, 10, 20 } }, { id = "c", points = { { 5, 5 }, { 30, 5 }, { 30, 40 } } } } })
S.define("m:two", { overlay = true, size = { 1280, 720 } })
check(S.start("m:one", { from = "menu", fn = print }), "opened")
check(#said == 2 and said[2]:find("function", 1, true), "what the save can't keep is said")
check(S.current().id == "m:one" and menuPage == S.PAGE and S.page() == S.VIEW, "on its page")
S.current().data.n = 1
S.open("two")
check(table.concat(S.stack(), " ") == "m:one m:two" and S.frozen(), "the mod's own by its short name, on top")
local chain = player.qmScenes.chains.m
check(#chain == 2 and chain[1].given.from == "menu" and chain[1].given.fn == nil, "the chain in the save")
S.leave()
check(S.current() == nil and menuPage == 2 and S.page() == nil, "back at the page it was opened from")
check(S.start("m:one") and #S.stack() == 2, "and on where he was")
S.back({ got = 1 })
check(#S.stack() == 1 and S.current().data.n == 1 and told[#told] == "in back", "back, its data there")
check(S.open("nowhere") == false, "no such scene")
S.close()
check(player.qmScenes.chains.m == nil and S.start("m:one") and #S.stack() == 1, "closed, it begins anew")
check(heard[1] == "open m:one" and heard[2] == "open m:two" and heard[3] == "load m:two" and heard[4] == "back m:one", "the events " .. table.concat(heard, ", "))

-- Spots: their boxes.
local function box(id) return table.concat(S.bounds(S.spot(id)), " ") end
check(box("a") == "50 50 150 150" and box("b") == "0 0 10 20" and box("c") == "5 5 30 40", "round each shape")

-- Actions.
check(S.act({ price = { coins = 4 }, set = { "x", "y" }, give = { coins = 1 } }, "m") and money == 7 and S.flag("m", "x") and S.flag("m", "y"), "paid, set and given")
check(S.act({ price = { coins = 40 }, set = "z" }, "m") == false and money == 7 and not S.flag("m", "z"), "too dear: nothing")
check(S.act({ price = { coins = 4 }, run = "Mod.no" }, "m") == false and money == 7, "refused: nothing paid")
check(S.price_text({ coins = 3 }) == "3 coins", "in words")

-- The camera: held in the picture, and to a spot.
S.look(0, 0, nil, 0)
local c = S.current().cam
check(c.zoom == S.current().least and c.x >= 640 / c.zoom, "never past the edge")
S.zoom_to("a", 0)
check(math.abs(c.zoom - 4) < 0.01, "as near as it goes")

-- Round the walls: two rooms and a gate between them.
local M = S.Map
local scene = { owner = "m", stage = { endLine = 1000 }, def = { walls = { { 600, 0, 620, 300 }, { 600, 400, 620, 720 } }, spots = { { id = "gate", box = { 600, 300, 620, 400 }, blocks = true } } } }
local function walk(x0, y0, x1, y1)
  local way = M.path(scene, x0, y0, x1, y1)
  local px, py = x0, y0
  for _, p in ipairs(way) do
    for i = 0, 50 do
      local x, y = px + (p[1] - px) * i / 50, py + (p[2] - py) * i / 50
      for _, w in ipairs(scene.def.walls) do check(not (x > w[1] and x < w[3] and y > w[2] and y < w[4]), "through a wall at " .. x .. " " .. y) end
    end
    px, py = p[1], p[2]
  end
  return way, px, py
end
local way, x, y = walk(100, 100, 300, 600)
check(#way == 1 and x == 300 and y == 600, "straight there")
way, x, y = walk(100, 100, 900, 100)
check(#way > 1 and #way < 7 and x == 900 and y == 100, "through the opening, in a few legs: " .. #way)
S.spots(scene)[1].shown, S.spots(scene)[1].locked = true, true
way, x, y = walk(100, 100, 900, 100)
check(x < 600, "shut, as near as he gets: " .. x)

-- A scene whose own code fails goes on without it.
S.define("m:bad", { enter = function() error("made to fail") end })
local n = #said
check(S.go("bad") and S.current().id == "m:bad" and #said == n + 1 and said[#said]:find("m:bad's enter failed", 1, true), "said, and open")
done()
"#,
    );
}

/// A mod's shared store: read back, a broken file and a write cut short lose nothing that can be
/// read, and two games that write keep each other's keys.
#[test]
fn shared_save() {
    let ser = qm_schema::dev_decompile!().join("includes/ser.lua");
    if !ser.is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let body = r#"
disk, full = {}, false
love = { filesystem = {
  getInfo = function(n) return disk[n] and {} or nil end,
  read = function(n) return disk[n] end,
  write = function(n, t) if full then return false end disk[n] = t return true end,
  remove = function(n) disk[n] = nil return true end,
} }
package.preload["includes/ser"] = function() return dofile([[SER]]) end
local function game() QM = nil dofile([[RUNTIME]]) return QM.Save.shared("example_mod") end
--RUNTIMES--
local FILE = "saveMode_example_mod.qm.shared.lua"
local one = game()
check(one.get("medals") == nil and next(disk) == nil, "nothing kept, nothing written")
check(one.set("medals", { cross = 2 }) and disk[FILE] and not disk[FILE .. ".pending"], "written at once")
one.get("medals").cross = 9
check(one.get("medals").cross == 2, "get gives a copy")
local before = disk[FILE]
one.set("medals", { cross = 2 })
check(disk[FILE] == before, "the same value is not written again")
-- Two games at once: each keeps what the other wrote.
local two = game()
one.set("a", 1)
two.set("b", 2)
check(two.get("medals").cross == 2 and two.get("a") == 1 and game().get("b") == 2, "both keys are there")
-- A write that stopped half way: the whole copy beside it is taken.
disk[FILE .. ".pending"], disk[FILE] = disk[FILE], disk[FILE]:sub(1, 20)
local back = game()
check(back.get("b") == 2 and disk[FILE .. ".damaged"], "the other copy, and the broken one put aside")
check(back.set("c", 3) and game().get("c") == 3 and game().get("a") == 1, "whole again")
-- A full disk: the value stays in play and goes along with the next write.
full = true
check(back.set("d", 4) == false and back.get("c") == 3, "told that it was not written")
full = false
back.set("e", 5)
check(game().get("d") == 4, "written with the next change")
back.clear()
check(next(game().all()) == nil, "cleared")
done()
"#
    .replace("SER", &ser.display().to_string())
    .replace(
        "RUNTIME]]",
        &format!(
            "{}]]",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/patch/save_runtime.lua")
                .display()
        ),
    );
    run(&[], &body);
}

/// `most`: the quietest gives way to a nearer one, clones count, and one that isn't nearer stays out.
#[test]
fn sound_limits() {
    run(
        &["sounds_runtime.lua"],
        r#"
local Source = {}
Source.__index = Source
function source() return setmetatable({ volume = 1 }, Source) end
function Source:clone() return setmetatable({ volume = self.volume }, Source) end
function Source:play() self.on = true return true end
function Source:stop() self.on = false end
function Source:isPlaying() return self.on == true end
function Source:getVolume() return self.volume end
function Source:setVolume(v) self.volume = v end
__qm_sound_sources = function() return { source(), qm_total = 1, qm_cum = { 1 } } end
--RUNTIMES--
local S = QM.Sounds
S.line("t:horn", { files = { { path = "horn.ogg" } }, most = 2 }, "t")
local far, near = S.play("t:horn", 0.2), S.play("t:horn", 0.5)
check(S.play("t:horn", 0.1) == nil and far.on and near.on, "one farther off than both is left out")
local close = S.play("t:horn", 0.8)
check(close.on and near.on and not far.on, "a nearer one takes the place of the farthest")
near:stop()
check(S.play("t:horn", 0.1) ~= nil, "one that has ended makes room")
local shot = source()
S.limit({ shot }, 1)
local a, b, free = shot:clone(), shot:clone(), source()
a:play() b:play() free:play()
check(a.on and not b.on and free.on, "a weapon's own shots are counted, others are not")
done()
"#,
    );
}

/// A blast that reaches only the end of a long hull: the handlers hear of it with an amount of 0,
/// and what they answer is taken. One the game measures itself is left to the game's own lines.
#[test]
fn blast_at_the_end_of_a_hull() {
    run(
        &["events_runtime.lua", "damage_runtime.lua"],
        r#"
player = { deployedTroops = {}, deployedVehicles = {}, gameState = 0 }
truckBody = { getWidth = function() return 80 end, getHeight = function() return 400 end }
--RUNTIMES--
local asked = {}
QM.Damage.on_vehicle(function(v, amount, source)
  asked[#asked + 1] = { side = source.side, direct = source.direct }
  if amount == 0 and source.kind == "blast" then return 30 end
end, "t")
-- It drives to the right: its picture's lower edge is ahead.
local truck = { tag = "truck", x = 1000, y = 300, rotation = -math.pi / 2, health = 100, maxHealth = 100, dead = 0 }
local function blast(x, y) __qm_veh_blast(truck, { x = x, y = y, atRadius = 25, fragRadius = 100, tag = "shell" }) end
blast(1210, 300)
check(#asked == 1 and asked[1].side == "front" and asked[1].direct and truck.health == 70, "against the front: " .. truck.health)
blast(1000, 460)
check(#asked == 1, "as far from its flank: not reached")
blast(1050, 300)
check(#asked == 1, "near the middle: the game's own")
done()
"#,
    );
}
