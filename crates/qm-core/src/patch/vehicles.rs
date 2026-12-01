//! Vehicles: the hook that hands the game's glancing-blow check (a direct anti-tank hit on a
//! Tiger or Churchill glances off half the time unless it comes from behind) to
//! `__qm_veh_struck` in `vehicles_runtime.lua`, so any vehicle can have its own chance. Added
//! when a loaded mod lists `vehicles` in `qm_features`, or an active faction sets a vehicle's
//! deflection. Stats, swaps and the `vehicle_spawned` event need no hook: `QM.Vehicles` wraps
//! the game's functions itself.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The feature name a mod lists to get the hook.
pub const FEATURE: &str = "vehicles";

/// (id, target, pattern, payload, times)
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[(
    "qm_vehicles_deflect",
    "includes/urb_engine.lua",
    r#"\(veh\.tag ~= "tiger" and veh\.tag ~= "churchill"\) or randNbr\(100\) > 50 or shooterBehind\(veh, (player\.explosions\[#player\.explosions\]\.dad)\)"#,
    r#"__qm_veh_struck(veh, ${1})"#,
    1,
)];

/// The feature name for vehicle variants: the drawing hook.
pub const VARIANTS_FEATURE: &str = "vehicle_variants";

/// (id, target, pattern, payload, times): the game draws a vehicle's parts by its tag
/// (`_G[soldier.tag.."Body"]` ...); a variant's are named by its `qmArt` instead.
pub const VARIANT_SITE: (&str, &str, &str, &str, usize) = (
    "qm_vehicles_variant_art",
    "includes/drawFiles.lua",
    r#"_G\[soldier\.tag\.\."(Body|Driver|Turret|Gunner|SecondTurretGunner|SecondTurret|Module)""#,
    r#"_G[(soldier.qmArt or soldier.tag).."${1}""#,
    33,
);

/// The hooks: the deflection one when a loaded mod lists `vehicles` or an active faction
/// sets a deflection; the drawing one when a mod lists `vehicle_variants` or an active faction
/// has variants.
pub fn build_vehicle_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let mut out = Vec::new();
    let asked = mods.iter().any(|m| m.features.contains(FEATURE));
    let faction = active.iter().any(|lf| {
        lf.faction
            .vehicles
            .iter()
            .any(|v| v.tweak.deflect.is_some() || v.tweak.deflect_behind.is_some())
            || lf
                .faction
                .vehicle_variants
                .iter()
                .any(|v| v.tweak.deflect.is_some() || v.tweak.deflect_behind.is_some())
    });
    if asked || faction {
        out.extend(SITES.iter().map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Vehicles: how often an anti-tank hit glances off, per vehicle",
                target,
                pattern,
                payload,
                *times,
            )
        }));
    }
    let variants = mods.iter().any(|m| m.features.contains(VARIANTS_FEATURE))
        || active
            .iter()
            .any(|lf| !lf.faction.vehicle_variants.is_empty());
    if variants {
        let (id, target, pattern, payload, times) = VARIANT_SITE;
        out.push(regex_patch_times(
            id,
            "QuarterMaster Vehicles: a variant is drawn with its own images",
            target,
            pattern,
            payload,
            times,
        ));
        // A variant's name in the vehicle tooltip, unless a faction's vehicle names already
        // add the same hook.
        let faction_label = active.iter().any(|lf| {
            lf.faction.vehicles.iter().any(|v| v.name.is_some())
                || lf.faction.vehicle_variants.iter().any(|v| v.name.is_some())
        });
        if !faction_label {
            let (id, target, pattern, payload, times) = LABEL_SITE;
            out.push(regex_patch_times(
                id,
                "QuarterMaster Vehicles: a variant's name in the vehicle tooltip",
                target,
                pattern,
                payload,
                times,
            ));
        }
    }
    out
}

/// The vehicle tooltip's name: the same hook a faction's vehicle names add.
pub const LABEL_SITE: (&str, &str, &str, &str, usize) = (
    "qm_vehicles_variant_label",
    "includes/urb_engine.lua",
    r#"player\.deployedVehicles\[id\]\.tag\.\."\|""#,
    r#"(__qm_vehicle_label and __qm_vehicle_label(player.deployedVehicles[id]) or player.deployedVehicles[id].tag).."|""#,
    1,
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The hook matches the game's code once.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_vehicle_patches(&[meta], &[]);
        assert_eq!(patches.len(), SITES.len());
        for (patch, (id, target, ..)) in patches.iter().zip(SITES) {
            let Patch::Regex(p) = patch else {
                panic!("{id} is a regex patch")
            };
            let text =
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{id}: {:?}", entry.warnings);
            let out = rope.to_string();
            assert!(
                out.contains("if(__qm_veh_struck(veh, player.explosions[#player.explosions].dad) or tag == \"howitzerExplosion\""),
                "{id}"
            );
        }
        assert!(build_vehicle_patches(&[ModMeta::default()], &[]).is_empty());

        // The drawing hook: every part lookup of the vehicle drawing code.
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [VARIANTS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_vehicle_patches(&[meta], &[]);
        assert_eq!(patches.len(), 2, "the drawing hook and the tooltip name");
        let Patch::Regex(label) = &patches[1] else {
            panic!("a regex patch")
        };
        let ltext =
            String::from_utf8_lossy(&std::fs::read(base.join(LABEL_SITE.1)).unwrap()).into_owned();
        let mut lrope = crop::Rope::from(ltext.as_str());
        let lentry = label
            .apply(LABEL_SITE.1, &mut lrope, Path::new("test"))
            .unwrap();
        assert_eq!(lentry.matched_count, 1, "{:?}", lentry.warnings);
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let target = VARIANT_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, VARIANT_SITE.4, "{:?}", entry.warnings);
        let out = rope.to_string();
        assert!(out.contains(r#"_G[(soldier.qmArt or soldier.tag).."Body"]"#));
        assert!(!out.contains(r#"_G[soldier.tag.."Turret"]"#));
        assert!(
            out.contains(r#"_G[soldier.tag.."_"..soldier.state]"#),
            "soldiers are left"
        );
    }

    fn lua() -> Option<&'static str> {
        ["luajit", "lua5.1", "lua"]
            .into_iter()
            .find(|exe| std::process::Command::new(exe).arg("-v").output().is_ok())
    }

    /// QM.Vehicles: stats and scale at spawn, group layers, deflection, swaps (to another
    /// vehicle, to none, by weight), the vehicle_spawned event, and qm.toml through QM.Data.
    #[test]
    fn the_runtime_in_a_lua_interpreter() {
        let Some(lua) = lua() else {
            eprintln!("skipping: needs a Lua interpreter");
            return;
        };
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/patch");
        let script = format!(
            r#"
local fails = 0
local function check(c, what) if not c then print("FAIL " .. what) fails = fails + 1 end end
local roll = 1
function randNbr(n) return math.min(roll, n) end
player = {{ deployedVehicles = {{}} }}
local function new(tag, faction, fields)
  local v = {{ tag = tag, faction = faction, health = 300, maxHealth = 300, speed = 48, pivotSpeed = 0.6, reloadTime = 6, callSign = "Easy" }}
  for k, x in pairs(fields or {{}}) do v[k] = x end
  player.deployedVehicles[#player.deployedVehicles + 1] = v
  standarize(v)
  return v
end
function standarize(v) v.atDam = 75 if v.tag == "sherman" then v.atDam = 125 end end
function spawnSherman() new("sherman", "allied") end
function spawnBike() new("bike", "axis", {{ health = 40, maxHealth = 40 }}) end
function spawnKubel() new("kubel", "axis", {{ health = 60, maxHealth = 60 }}) end
function spawnTiger() new("tiger", "axis") end
function spawnR35(x, y) new("r35", "axis", {{ x = x, y = y }}) end
function vehicleCleanup() end
behind = false
asked = 0
function shooterBehind(v, s) asked = asked + 1 return behind end
dofile([[{events}]])
dofile([[{data}]])
dofile([[{veh}]])
local V = QM.Vehicles
local seen = {{}}
QM.Events.on("vehicle_spawned", function(v) seen[#seen + 1] = v.tag end)

-- Stats and scale, tag over side over all; health sets max health.
V.set("sherman", {{ stats = {{ health = 220, reload_time = 8, at_dam = 140 }} }})
V.set("allied", {{ scale = {{ speed = 1.5 }} }})
V.set("all", {{ stats = {{ health = 999 }}, scale = {{ pivot_speed = 2 }} }})
spawnSherman()
local s = player.deployedVehicles[#player.deployedVehicles]
check(s.health == 220 and s.maxHealth == 220, "tag stats win, max health follows: " .. tostring(s.health) .. " " .. tostring(s.maxHealth))
check(s.reloadTime == 8 and s.atDam == 140, "stats after standarize")
check(s.speed == 72, "side scale, whole numbers stay whole: " .. tostring(s.speed))
check(math.abs(s.pivotSpeed - 1.2) < 1e-9, "all scale: " .. tostring(s.pivotSpeed))
check(s.qmMade and seen[#seen] == "sherman", "made once, and sent as an event")
standarize(s)
check(s.health == 220 and #seen == 1, "a second standarize leaves it")

-- A range rolls a whole number.
V.set("tiger", {{ stats = {{ health = {{ 500, 600 }} }} }})
roll = 7
spawnTiger()
local t = player.deployedVehicles[#player.deployedVehicles]
check(t.health == 506 and t.maxHealth == 506, "rolled: " .. tostring(t.health))

-- Deflection: the game's Tiger, a set percent, from behind.
roll = 40
check(__qm_veh_struck(t, nil) == false, "a Tiger shrugs off 50% (roll 40)")
roll = 60
check(__qm_veh_struck(t, nil) == true, "a Tiger is hit (roll 60)")
asked = 0
check(__qm_veh_struck(s, nil) == true, "a Sherman never deflects")
check(asked == 0, "no front or behind asked of a vehicle that never deflects")
V.set("sherman", {{ deflect = 100 }})
local gunner = {{ rotation = 0 }}
check(__qm_veh_struck(s, gunner) == false, "deflect 100")
behind = true
check(__qm_veh_struck(s, gunner) == true, "but not from behind")
asked = 0
check(__qm_veh_struck(s, nil) == false and asked == 0, "no shooter (a barrage): from the front, nothing asked")
V.set("sherman", {{ deflect_behind = 100 }})
check(__qm_veh_struck(s, gunner) == false, "deflect_behind 100")
behind = false

-- Swaps: another vehicle, none, by weight; a swapped-to vehicle that is swapped spawns as itself.
V.swap("bike", "kubel")
local n = #player.deployedVehicles
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].tag == "kubel" and #player.deployedVehicles == n + 1, "a bike becomes a kubel")
V.swap("kubel", "bike")
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].tag == "kubel", "no loop: bike -> kubel")
V.swap("kubel", nil)
V.swap("bike", "none")
n = #player.deployedVehicles
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].qmGone == true, "none: marked")
vehicleCleanup()
check(#player.deployedVehicles == n, "none: gone by the next cleanup")
V.swap("bike", {{ kubel = 1, none = 3 }})
roll = 1
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].tag == "kubel", "weights: kubel sorts first")
roll = 4
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].qmGone == true, "weights: none")
vehicleCleanup()
V.swap("bike", "r35")
spawnBike()
check(player.deployedVehicles[#player.deployedVehicles].tag == "bike", "an r35 needs a spot: no swap")

-- spawn(), and qm.toml through QM.Data.
V.swap("bike", nil)
local b = V.spawn("bike", 500, 300)
check(b and b.tag == "bike" and b.x == 500 and b.y == 300, "spawn")
QM.Data.apply("example_mod", {{ vehicles = {{ kubel = {{ stats = {{ health = 80 }}, call_signs = {{ "Fritz" }} }} }} }})
spawnKubel()
local k = player.deployedVehicles[#player.deployedVehicles]
check(k.health == 80 and k.callSign == "Fritz", "qm.toml")
check(V.get("kubel").stats.health == 80, "get")

if fails > 0 then os.exit(1) end
print("ok")
"#,
            events = dir.join("events_runtime.lua").display(),
            data = dir.join("data_runtime.lua").display(),
            veh = dir.join("vehicles_runtime.lua").display(),
        );
        let out = std::process::Command::new(lua)
            .arg("-e")
            .arg(&script)
            .output()
            .expect("runs lua");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success() && text.contains("ok"), "{text}");
    }
}
