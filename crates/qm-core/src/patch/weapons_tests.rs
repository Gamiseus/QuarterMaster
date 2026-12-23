use super::*;
use std::path::Path;
use std::process::Command;

fn meta(features: &[&str]) -> ModMeta {
    ModMeta {
        id: "example_mod".into(),
        features: features.iter().map(|f| f.to_string()).collect(),
        ..ModMeta::default()
    }
}

fn lua() -> Option<&'static str> {
    ["luajit", "lua5.1", "lua"]
        .into_iter()
        .find(|exe| Command::new(exe).arg("-v").output().is_ok())
}

fn decompile() -> std::path::PathBuf {
    qm_schema::dev_decompile!()
}

/// Every hook matches the game's code as many times as it says, the hooks don't step on each
/// other, and the patched files still compile.
#[test]
fn hooks_fit_the_games_code() {
    let base = decompile();
    if !base.join("includes/urb_engine.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let patches = build_weapon_patches(&[meta(&[FEATURE])], &[]);
    assert_eq!(patches.len(), SITES.len());
    let mut files: std::collections::BTreeMap<String, String> = Default::default();
    for (patch, site) in patches.iter().zip(SITES) {
        let Patch::Regex(p) = patch else {
            panic!("{} is a regex patch", site.id)
        };
        let target = p.target.primary().to_string();
        let text = files.entry(target.clone()).or_insert_with(|| {
            String::from_utf8_lossy(&std::fs::read(base.join(&target)).unwrap()).into_owned()
        });
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(
            entry.matched_count, site.times,
            "{} on {target}: {:?}",
            site.id, entry.warnings
        );
        *text = rope.to_string();
    }
    let draw = &files["includes/drawFiles.lua"];
    for view in ["top", "side"] {
        assert!(draw.contains(&format!(
            r#"__qm_pose_draw(soldier, _G["{view}_"..soldier.weapon.tag], soldier.x, soldier.y, soldier.rotation+angleAdjust"#
        )));
    }
    let urb = &files["includes/urb_engine.lua"];
    let ai = &files["includes/ai.lua"];
    for f in [urb, ai] {
        assert!(f.contains("if(__qm_wk_can_fire(player.deployedTroops[idz])) then"));
        assert!(f.contains("if(__qm_wk_casing(player.deployedTroops[idz])) then elseif("));
        assert!(!f.contains(r#"weapon.class == "smg""#), "every SMG check");
        assert!(!f.contains(r#"weapon.tag == "irstg44""#), "every IR check");
    }
    assert!(urb.contains("createExplosion(__qm_wk_burst(shooter.weapon), target.x + (25 - randNbr(50)), target.y + (25 - randNbr(50)))"));
    assert!(!urb.contains(r#"weapon.tag == "pz39""#));
    assert!(
        !urb.contains(r#"player.deployedTroops[idz].weapon.tag == "shotgun") then"#),
        "both close-range checks"
    );
    assert!(urb.contains("if(__qm_wk_fires(player.deployedTroops[idz], player.deployedTroops[tgt])) then elseif(dicez < baseBonus) then"));
    assert!(ai.contains("if(__qm_wk_fires(player.deployedTroops[idz], player.deployedVehicles[tgt])) then elseif(randNbr(100) < baseBonus) then"));
    let prone = regex::Regex::new(r#"\.bipod == 1 or [\w.\[\]]+\.primarySwap ~= """#).unwrap();
    assert!(!prone.is_match(&ai), "no prone check left");
    assert_eq!(ai.matches("__qm_wk_prone(").count(), 5, "every prone check");
    for f in [urb, ai] {
        assert!(f.contains("if(not __qm_wk_prone_fire(player.deployedTroops[idz])) then"));
    }
    assert!(urb.contains(
        "local damage = math.max(0, randNbr(attacker.hthDamage) + __qm_wk_melee_damage(attacker))"
    ));
    assert!(urb.contains("aSkill = aSkill + __qm_wk_melee_skill(attacker)"));
    assert!(urb.contains("local dicer = __qm_wk_vehicle_damage(shooter.weapon, target)"));
    assert_eq!(
        urb.matches("__qm_wk_vehicle_hit(shooter, target)").count(),
        1,
        "only in bulletHitMetal"
    );
    let Some(lua) = lua() else { return };
    let dir = tempfile::tempdir().unwrap();
    for (target, text) in &files {
        let p = dir.path().join(target.replace('/', "_"));
        std::fs::write(&p, text).unwrap();
        let out = Command::new(lua)
            .arg("-e")
            .arg(format!(
                "assert((loadstring or load)(io.open([[{}]], 'rb'):read('*a')))",
                p.display()
            ))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{target} does not compile: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn hooks_only_when_asked() {
    assert!(build_weapon_patches(&[meta(&["ordnance"])], &[]).is_empty());
    assert_eq!(
        build_weapon_patches(&[meta(&[]), meta(&[FEATURE])], &[]).len(),
        SITES.len()
    );
}

/// QM.Weapons: kinds, like, the checks' answers with and without behaviour, and a weapon that
/// fires ordnance.
#[test]
fn the_runtime_in_a_lua_interpreter() {
    let Some(lua) = lua() else {
        eprintln!("skipping: needs a Lua interpreter");
        return;
    };
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/patch/weapons_runtime.lua");
    let script = format!(
        r#"
local fails = 0
local function check(c, what) if not c then print("FAIL " .. what) fails = fails + 1 end end
player = {{ particles = {{}} }}
local texts = {{}}
function addParticle(p, name, x, y, r) p.name = name end
function floatyText(d, t) texts[#texts + 1] = t end
function randNbr(n) return n end
local launched
function distanceCheck(x1, y1, x2, y2) return math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) end
function mapReset() return "reset" end
QM = {{ Ordnance = {{ byId = {{ rocket = {{ id = "rocket", kind = "thrown" }}, rg = {{ id = "rg", kind = "rifle", sprite = "rgImg", range = 100 }} }},
  launch = function(d, g, x, y) launched = {{ g.id, x, y }} end,
  launchFlat = function(d, g, x, y)
    local img = _G[g.sprite]
    local part = {{ name = "rifleGrenade", targetx = x, targety = y, qmOrdnance = g.id, sprite = g.sprite,
      xoffset = img:getWidth() / 2, yoffset = img:getHeight() / 2 }}
    table.insert(player.particles, part)
    return part
  end }} }}
rgImg = {{ getWidth = function() return 10 end, getHeight = function() return 20 end }}
dofile([[{runtime}]])
local W = QM.Weapons

-- No behaviour: the game's answers.
local boys = {{ tag = "boysRifle", class = "atRifle", ammo = 10 }}
local m1 = {{ tag = "m1", class = "", ammo = 0 }}
local d = {{ weapon = boys, atRifleShot = 2, primarySwap = "m1", x = 0, y = 0, rotation = 0, skill = 60 }}
check(__qm_wk_charges(boys) and not __qm_wk_charges(m1), "charges by class")
check(__qm_wk_can_fire(d) and __qm_wk_switch_back(d), "the Boys fires its shots and switches back")
check(__qm_wk_heavy_hits(boys) and __qm_wk_burst(boys) == "flakExplosion", "Boys hits")
check(__qm_wk_burst({{ tag = "pz39", class = "atRifle" }}) == "pzExplosion", "PzB burst")
check(__qm_wk_burst(m1) == nil and __qm_wk_tracer(m1) == "tracer" and __qm_wk_tracer(boys) == "tracerAA", "tracers")
check(__qm_wk_pellets({{ tag = "shotgun" }}) and __qm_wk_close_range({{ tag = "shotgun" }}) and not __qm_wk_pellets(m1), "shotgun")
check(__qm_wk_suppressed({{ tag = "stenMKVI" }}) and __qm_wk_reveal_chance(m1) == 5, "Sten")
check(__qm_wk_night_sight({{ tag = "irstg44" }}) and not __qm_wk_night_sight(m1), "IR sight")
check(__qm_wk_counts_as({{ tag = "tommy", class = "smg" }}) == "smg", "counts_as by class")
check(not __qm_wk_casing(d) and not __qm_wk_fires(d, {{ x = 1, y = 1 }}), "no casing or ordnance of its own")

-- A kind like the Boys on a magazine, and a weapon of it.
W.kind("at_rifle", {{ like = "boysRifle", ammo = "magazine" }})
local k = W.set("ptrd", {{ kind = "at_rifle", casing = "big_shell" }})
check(k.ammo == "magazine" and k.when_empty == "reload" and k.heavy_hits == true, "kind and like")
local ptrd = {{ tag = "ptrd", class = "atRifle", ammo = 1 }}
local p = {{ weapon = ptrd, atRifleShot = 0, primarySwap = "", x = 0, y = 0, rotation = 0 }}
check(__qm_wk_can_fire(p) and not __qm_wk_charges(ptrd) and not __qm_wk_switch_back(p), "a main-weapon AT rifle")
ptrd.ammo = 0
check(__qm_wk_empty(p) and not __qm_wk_can_fire(p), "empty is its magazine")
check(__qm_wk_casing(p), "its own casing")
check(__qm_wk_gibs(ptrd) and __qm_wk_tracer(ptrd) == "tracerAA", "like the Boys")

-- A tag changes behaviour; a table that changes guns is read as its new tag.
ptrd.tag = "m1"
check(not __qm_wk_heavy_hits(ptrd), "read by tag")
W.set("m1", {{ counts_as = "lmg", night_sight = true, tracer = "red", vehicle_burst = "none", heavy_hits = true }})
check(__qm_wk_counts_as(m1) == "lmg" and __qm_wk_night_sight(m1) and __qm_wk_tracer(m1) == "tracerRed", "set keys")
check(__qm_wk_burst(m1) == nil, "vehicle_burst none wins over heavy_hits")
W.clear("m1")
check(W.get("m1") == nil and __qm_wk_counts_as(m1) == "", "clear")

-- Wrong keys and values are left out.
local bad = W.set("x", {{ ammo = "belt", wings = true, gibs = "yes", suppressed = true }})
check(bad.ammo == nil and bad.wings == nil and bad.gibs == nil and bad.suppressed == true, "cleaned")

-- Fires: the ordnance leaves towards the target, spread by skill; an unknown one fires bullets.
W.set("bazooka", {{ fires = "rocket" }})
local b = {{ weapon = {{ tag = "bazooka" }}, x = 0, y = 0, skill = 60 }}
check(__qm_wk_fires(b, {{ x = 100, y = 200 }}) and launched[1] == "rocket" and launched[2] == 140 and launched[3] == 240, "fires")
W.set("bazooka", {{ fires = "missing" }})
check(not __qm_wk_fires(b, {{ x = 1, y = 1 }}), "unknown ordnance fires bullets")

-- fires_chance: only that share of shots (randNbr(100) is 100 here: above 50, so a bullet).
W.set("rifle_cup", {{ fires = "rocket", fires_chance = 50 }})
local rc = {{ weapon = {{ tag = "rifle_cup" }}, x = 0, y = 0, skill = 60 }}
check(not __qm_wk_fires(rc, {{ x = 1, y = 1 }}), "a shot above the chance is a bullet")
local roll = randNbr
randNbr = function(n) if n == 100 then return 10 end return n end
check(__qm_wk_fires(rc, {{ x = 1, y = 1 }}), "a shot within the chance is the ordnance")
randNbr = roll

-- fires_ammo: its own rounds, which pay for the shot's bullet, then bullets; full next battle.
W.set("ugl", {{ fires = "rg", fires_ammo = 2 }})
local u = {{ weapon = {{ tag = "ugl", class = "", ammo = 29 }}, x = 0, y = 0, rotation = 0, skill = 60 }}
player.particles = {{}}
check(__qm_wk_fires(u, {{ x = 50, y = 0 }}) and u.weapon.qmRounds == 1 and u.weapon.ammo == 30, "a round, the bullet given back")
local part = player.particles[#player.particles]
check(part and part.name == "rifleGrenade" and part.qmOrdnance == "rg" and part.sprite == "rgImg" and part.yoffset == 10, "a rifle ordnance flies as a rifle grenade")
check(texts[#texts] == "1 rounds left", "rounds left shown")
check(__qm_wk_fires(u, {{ x = 500, y = 0 }}) and u.weapon.qmRounds == 0, "the last round")
check(player.particles[#player.particles].targetx <= 100, "no farther than the ordnance's range")
check(not __qm_wk_fires(u, {{ x = 50, y = 0 }}), "out of rounds: bullets")
-- Saved empty in an earlier session's first battle: full in this session's.
local saved = {{ weapon = {{ tag = "ugl", class = "", ammo = 29, qmRoundsTag = "ugl", qmRoundsBattle = 0, qmRounds = 0 }}, x = 0, y = 0, rotation = 0, skill = 60 }}
check(__qm_wk_fires(saved, {{ x = 50, y = 0 }}) and saved.weapon.qmRounds == 1, "full again after a restart")
local was = W.battle
check(mapReset() == "reset" and W.battle == was + 1, "a new battle is counted")
check(__qm_wk_fires(u, {{ x = 50, y = 0 }}) and u.weapon.qmRounds == 1, "full again in a new battle")
u.weapon.tag = "m1"
check(W.rounds(u.weapon) == nil, "another gun has no rounds")

-- Prone: the game's (a bipod, or a picked-up AT rifle), and the key both ways.
local s = {{ weapon = {{ tag = "m1" }}, bipod = 0, primarySwap = "" }}
check(not __qm_wk_prone(s) and not __qm_wk_prone_fire(s), "standing")
s.primarySwap = "boysRifle"
check(__qm_wk_prone(s), "a picked-up AT rifle lies down")
W.set("dp", {{ prone = true }})
local dp = {{ weapon = {{ tag = "dp" }}, bipod = 0, primarySwap = "" }}
check(__qm_wk_prone(dp) and __qm_wk_prone_fire(dp), "prone = true")
W.set("boysRifle", {{ prone = false }})
s.weapon = {{ tag = "boysRifle" }}
check(not __qm_wk_prone(s), "prone = false keeps a picked-up one standing")
s.bipod = 1
check(__qm_wk_prone(s), "a bipod still lies down")
W.clear("boysRifle")

-- Melee: added to damage and the rolls; a range rolls a whole number in it.
W.set("m44", {{ melee_damage = {{ 10, 50 }}, melee_skill = 15, melee_defense = 5 }})
local m = {{ weapon = {{ tag = "m44" }} }}
check(__qm_wk_melee_damage(m) == 50 and __qm_wk_melee_skill(m) == 15 and __qm_wk_melee_defense(m) == 5, "melee")
check(__qm_wk_melee_damage({{ weapon = m1 }}) == 0, "no melee keys add nothing")
check(W.set("x", {{ melee_damage = {{ 9, 2 }} }}).melee_damage == nil, "a range the wrong way round is left out")

-- Vehicle damage: by tag, then armour level, else the game's AT rifle dice.
check(__qm_wk_vehicle_damage(boys, {{ tag = "puma", armor = 2 }}) == 10 and __qm_wk_vehicle_damage(boys, {{ tag = "sdkfz", armor = 1 }}) == 50, "the game's dice")
W.set("ptrs", {{ armor_hit = true, vehicle_damage = {{ armor_1 = {{ 20, 50 }}, armor_2 = 5, puma = {{ 8, 18 }} }} }})
local ptrs = {{ tag = "ptrs", class = "atRifle" }}
check(__qm_wk_vehicle_damage(ptrs, {{ tag = "puma", armor = 2 }}) == 18, "by tag")
check(__qm_wk_vehicle_damage(ptrs, {{ tag = "tiger", armor = 2 }}) == 5, "by armour")
check(__qm_wk_vehicle_damage(ptrs, {{ tag = "sdkfz", armor = 1 }}) == 50, "a range by armour")
player.topParticles = {{}}
W.set("dshk", {{ vehicle_damage = {{ armor_1 = 6 }} }})
local v = {{ tag = "sdkfz", armor = 1, health = 100, x = 0, y = 0 }}
__qm_wk_vehicle_hit({{ armor = 0, rotation = 0, weapon = {{ tag = "dshk" }} }}, v)
check(v.health == 94 and #player.topParticles == 3, "a heavy MG's hit")
__qm_wk_vehicle_hit({{ armor = 0, rotation = 0, weapon = ptrs }}, v)
check(v.health == 94, "an AT rifle's hit is rolled in its own branch, once")
__qm_wk_vehicle_hit({{ armor = 0, rotation = 0, weapon = m1 }}, v)
check(v.health == 94, "a weapon without the key does nothing")
print(fails == 0 and "ok" or "failed")
"#,
        runtime = runtime.display()
    );
    let out = Command::new(lua).arg("-e").arg(script).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success() && text.trim_end().ends_with("ok"),
        "weapons runtime failed:\n{text}"
    );
}
