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
    script.push_str(body.split("--RUNTIMES--").nth(1).unwrap_or(body));
    let out = Command::new(lua).arg("-e").arg(&script).output().unwrap();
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
a.weapon = { tag = "m1" }
buffUpdate()
check(a.penetration == 0 and #a.buff == 1, "gone with the weapon")
local g = soldier(50, "axis", "rifle", "ptrd")
buffUpdate()
check(g.penetration == 35 and g.pinResist == 0, "the class buff is the Allies' only; the weapon's anyone's")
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

/// Ordnance and walls: wall_immune at the throw, wall_pass (in, no bounce while inside, back
/// in on the way out), wall_pass_range by distance, and scatter by share and experience.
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
for i = 1, 34 do A.change(i, { remove = true }) end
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

-- A save with an ability whose mod is gone.
player.skill[4] = { name = "Gone", id = 123456, rarity = 2, timer = 5 }
player.skillPick[1].id = 123457
A.tidy()
check(player.skill[4].id == 0 and player.skill[4].name == "" and player.skillPick[1].id ~= 123457, "tidied")
done()
"#,
    );
}

/// QM.Conditions: new conditions in the draw (weights, the game's rules), like through
/// checkBc, side buffs, vehicle swaps while one holds, loot and call-ins at the start,
/// condition_start, and old saves tidied.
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

-- The draw: only the new one and two game ones, by weight.
for i = 1, 74 do C.change(i, { remove = true }) end
C.change("barrage", { remove = false, weight = 1 })
C.change("violence_of_action", { remove = false, weight = 1 })
seq = { 0.1, 0.1, 0.9 }
setNewBc()
local ids = { player.bc[1].id, player.bc[2].id, player.bc[3].id }
check(ids[1] == 1 and ids[2] == 6 and ids[3] == n, "drawn: " .. table.concat(ids, " "))
player.gainz = 1
seq = { 0.1, 0.1, 0.1 }
setNewBc()
check(player.bc[1].id == 10, "no Violence of Action on the beach: " .. player.bc[1].id)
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

-- A save with a condition whose mod is gone.
player.bc = { { id = 123456 }, { id = 2 }, { id = 3 } }
C.tidy()
check(player.bc[1].id >= 1 and player.bc[1].id <= 74 and player.bc[1].id ~= 2 and player.bc[1].id ~= 3, "tidied: " .. player.bc[1].id)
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
t34Body, t34Husk, t34Debris = {"T34 body"}, {"T34 husk"}, {"T34 debris"}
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
check(V.label(t) == "T-34/76" and V.label(s) == nil, "label")

shermanExplo(t)
check(player.deco[1].name == "qmv_t34_76_husk" and player.deco[1].qmBase == "sherman_husk", "its wreck")
check(player.particles[1].sprite == "qmv_t34_76_debris2" and player.particles[2].sprite == "smoke1", "its debris")
shermanExplo(s)
check(player.deco[2].name == "sherman_husk", "the base's wreck stays")

-- A save made with the variant, loaded without it.
V.byVariant.t34_76 = nil
qmv_t34_76Body, qmv_t34_76_husk = nil, nil
V.tidy()
check(t.qmArt == nil and player.deco[1].name == "sherman_husk", "tidied")
done()
"#,
    );
}
