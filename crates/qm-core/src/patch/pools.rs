//! Item pools: the hooks that hand the game's item lists (what a dead enemy drops, the special
//! ammo a loot_ammo drop becomes, what a supply crate holds) to `__qm_pool` in
//! `pools_runtime.lua`, which gives them back with every mod's `[pools]` edits. Added when a
//! loaded mod lists `item_pools` in `qm_features`, or an active faction edits an item pool.
//! Weapon pools need no hook: `QM.Pools` wraps the game's draw function itself.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The feature name a mod lists to get the hooks.
pub const FEATURE: &str = "item_pools";

/// (id, target, pattern, payload, times)
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_pools_loot",
        "main.lua",
        r"(\n[ \t]*)lootTable = (\{[^\n]*\})",
        r#"${1}lootTable = __qm_pool("loot", ${2})"#,
        1,
    ),
    (
        "qm_pools_ammo_loot",
        "main.lua",
        r"(\n[ \t]*)ammoLoot = (\{[^\n]*\})",
        r#"${1}ammoLoot = __qm_pool("ammo_loot", ${2})"#,
        1,
    ),
    // Every supply crate's list: the AI's crates (ai.lua), the trench mode's, the player's and
    // the AI's crate buttons and the cargo drop (urb_engine.lua, one list over several lines),
    // and a crate shot open (particlesSystem.lua). A list holds only names, so it runs to the
    // first closing brace.
    (
        "qm_pools_supply",
        "includes/ai.lua",
        r"local supplyLoot = (\{[^}]*\})",
        r#"local supplyLoot = __qm_pool("supply", ${1})"#,
        1,
    ),
    (
        "qm_pools_supply_trench",
        "includes/trench.lua",
        r"local supplyLoot = (\{[^}]*\})",
        r#"local supplyLoot = __qm_pool("supply", ${1})"#,
        1,
    ),
    (
        "qm_pools_supply_crates",
        "includes/urb_engine.lua",
        r"local supplyLoot = (\{[^}]*\})",
        r#"local supplyLoot = __qm_pool("supply", ${1})"#,
        3,
    ),
    (
        "qm_pools_supply_shot_open",
        "includes/particlesSystem.lua",
        r"local supplyLoot = (\{[^}]*\})",
        r#"local supplyLoot = __qm_pool("supply", ${1})"#,
        1,
    ),
];

/// The hooks, when a loaded mod lists the feature or an active faction edits an item pool.
pub fn build_pool_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let asked = mods.iter().any(|m| m.features.contains(FEATURE));
    let faction = active.iter().any(|lf| {
        lf.faction
            .pools
            .keys()
            .any(|p| qm_schema::faction::vanilla::is_item_pool(p))
    });
    if !asked && !faction {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Pools: an item list goes through the mods' [pools]",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {

    use std::path::Path;

    fn lua() -> Option<&'static str> {
        ["luajit", "lua5.1", "lua"]
            .into_iter()
            .find(|exe| std::process::Command::new(exe).arg("-v").output().is_ok())
    }

    /// QM.Pools: item lists through the hook, weights, only, remove, a weapon pool's function,
    /// and tables from qm.toml through QM.Data.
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
getRandomGruntGun = function() return "m1" end
dofile([[{data}]])
dofile([[{pools}]])
local P = QM.Pools
local function count(list, t) local n = 0 for _, x in ipairs(list) do if x == t then n = n + 1 end end return n end

-- An item list goes through unchanged until something edits it.
lootTable = __qm_pool("loot", {{ "loot_molotov", "loot_contactFrag", "loot_beer" }})
check(#lootTable == 3, "unchanged")
P.edit("loot", {{ remove = {{ "loot_contactFrag" }}, add = {{ "loot_panzerFaust" }}, weights = {{ loot_beer = 3 }} }})
check(count(lootTable, "loot_contactFrag") == 0 and count(lootTable, "loot_panzerFaust") == 1 and count(lootTable, "loot_beer") == 3, "an edit after the game made its list")
local again = __qm_pool("loot", {{ "loot_molotov", "loot_contactFrag", "loot_beer" }})
check(#again == 5, "and when it makes it again")
P.edit("supply", {{ only = {{ "loot_medPack", "loot_ration" }}, weights = {{ loot_ration = 0 }} }})
local crate = __qm_pool("supply", {{ "loot_bangalore", "loot_beer" }})
check(#crate == 1 and crate[1] == "loot_medPack", "only, with a weight of 0 taking one out")
P.clear("loot")
check(#lootTable == 3, "clear")
P.edit("ammo_loot", {{ only = {{}}, weights = {{}} }})
check(#__qm_pool("ammo_loot", {{ "loot_magnum" }}) == 1, "an empty pool keeps the game's")

-- A weapon pool: its function is wrapped; only and weights make it a list of its own.
P.edit("grunt", {{ add = {{ "ptrd" }} }})
roll = 1
check(getRandomGruntGun() == "ptrd", "an added weapon comes up")
roll = 99
check(getRandomGruntGun() == "m1", "the rest from the function that was there")
P.edit("grunt", {{ remove = {{ "m1" }} }})
check(getRandomGruntGun() ~= "m1", "a removed weapon is drawn again")
P.edit("grunt", {{ only = {{ "mosin" }} }})
roll = 1
check(getRandomGruntGun() == "mosin" or getRandomGruntGun() == "ptrd", "only")
check(not P.edit("nope", {{}}), "not a pool")

-- A supply depot's gun crate draws the scoped G43 too, also from an edited pool.
getRandomGermGun = function(source) return source == "gunCrate" and "scopedG43" or "k98" end
P.edit("axis", {{ weights = {{ g98 = 3 }} }})
local function draws(...)
  local seen = {{}}
  for i = 1, 30 do roll = i seen[getRandomGermGun(...)] = true end
  return seen
end
check(draws("gunCrate").scopedG43 and draws("gunCrate").k98, "with weights, the crate's scoped G43")
check(not draws().scopedG43, "and none elsewhere")

-- qm.toml tables through QM.Data.
QM.Data.apply("example_mod", {{ pools = {{ loot = {{ add = {{ "loot_dagger" }} }} }} }})
check(count(lootTable, "loot_dagger") == 1, "[pools] from qm.toml")
QM.Data.apply("example_mod", {{ wings = {{}} }})
print(fails == 0 and "ok" or "failed")
"#,
            data = dir.join("data_runtime.lua").display(),
            pools = dir.join("pools_runtime.lua").display()
        );
        let out = std::process::Command::new(lua)
            .arg("-e")
            .arg(script)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.trim_end().ends_with("ok"),
            "pools runtime failed:
{text}"
        );
    }
}
