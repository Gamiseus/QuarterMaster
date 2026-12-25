//! The game's drawing layers (draw_runtime.lua). `drawState0` (`includes/drawFiles.lua`) draws
//! the decals, the particles, the top particles, the soldiers, the animals, the vehicles and the
//! planes in loops over the game's lists. Each hook wraps one loop, as it stands after every mod's
//! patches inside it, in a function handed to `__qm_layer`: by default that runs it once, as
//! the game does, then draws QuarterMaster's own list of that layer; a taker (`QM.Draw.take`)
//! can run it over any list instead. The decal hook comes for a mod that lists `decals`, the
//! particle hooks for one that lists `particles`, the rest for one that lists `draw_layers`,
//! with the two places (`QM.Draw.at`) over the roofs and over the night.

use crate::patch::faction::regex_patch_times;
use crate::patch::menu::MENU_PATCH_PRIORITY;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{DECALS_FEATURE, DRAW_LAYERS_FEATURE, PARTICLES_FEATURE};

const TARGET: &str = "includes/drawFiles.lua";

/// (feature, id, pattern, payload) for each hook. A loop runs from its first line to the
/// first `end` at its own indent.
pub fn sites() -> [(&'static str, &'static str, &'static str, &'static str); 12] {
    [
        (
            DECALS_FEATURE,
            "qm_layer_decals",
            r"(  for n=1, #player\.deco, 1 do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"decals\", function()\n${1}\n  end)${2}",
        ),
        (
            PARTICLES_FEATURE,
            "qm_layer_particles",
            r"(  for i=1, #player\.particles, 1 do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"particles\", function()\n${1}\n  end)${2}",
        ),
        (
            PARTICLES_FEATURE,
            "qm_layer_top_particles",
            r"(    for i=1, #player\.topParticles, 1 do\r?\n(?s:.*?)\n    end)(\r?\n)",
            "    __qm_layer(\"top_particles\", function()\n${1}\n    end)${2}",
        ),
        // The game skips that loop when it has no top particle of its own; the mods' are drawn.
        (
            PARTICLES_FEATURE,
            "qm_layer_top_empty",
            r"(\r?\n)([ \t]*)(if landingTime then\r?\n[ \t]*Landing\.overhead)",
            "${1}${2}if #player.topParticles == 0 then __qm_layer(\"top_particles\", function() end) end${1}${2}${3}",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_layer_soldiers",
            r"(  for i, troop in ipairs\(player\.deployedTroops\) do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"soldiers\", function()\n${1}\n  end)${2}",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_layer_animals",
            r"(  for i, soldier in ipairs\(player\.neutrals\) do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"animals\", function()\n${1}\n  end)${2}",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_layer_vehicles",
            r"(  for i, soldier in ipairs\(player\.deployedVehicles\) do\r?\n    foo = 0(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"vehicles\", function()\n${1}\n  end)${2}",
        ),
        // The camera's and the aircraft's hooks stand before `for` on this line.
        (
            DRAW_LAYERS_FEATURE,
            "qm_layer_planes",
            r"(for i=1, #player\.planes, 1 do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "__qm_layer(\"planes\", function()\n${1}\n  end)${2}",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_draw_recruit",
            r"i == recruitmentTarget",
            "__qm_recruit(player.deployedTroops[i], recruitmentTarget)",
        ),
        // The landing times each man's movement by his place in the list.
        (
            DRAW_LAYERS_FEATURE,
            "qm_draw_landing",
            r"Landing\.passenger\(player\.bgx,troop,i\)",
            "Landing.passenger(player.bgx,troop,__qm_troop_index(troop,i))",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_draw_sky",
            r"(\r?\n)([ \t]*)(if\(#player\.topParticles > 0\) then)",
            "${1}${2}if __qm_place then __qm_place(\"sky\") end${1}${2}${3}",
        ),
        (
            DRAW_LAYERS_FEATURE,
            "qm_draw_lights",
            r"(\r?\n)([ \t]*)(if Mazocore\.active\(player\) then Mazocore\.drawCommandDrops\(player\) end)",
            "${1}${2}if __qm_place then __qm_place(\"lights\") end${1}${2}${3}",
        ),
    ]
}

/// The hooks that go in after every other: the planes' loop with what others put before it left
/// outside, and the sky over the zones, which are drawn at the same line.
const LAST: [&str; 2] = ["qm_layer_planes", "qm_draw_sky"];

/// The hooks for the features the loaded mods list. `looks`: a faction's weapons have a beam, or a
/// tracer or casing of their own, which are particles of QuarterMaster's, as a mod's with
/// `weapon_looks` are.
pub fn build_layer_patches(mods: &[ModMeta], looks: bool) -> Vec<Patch> {
    let lists = |f: &str| mods.iter().any(|m| m.features.contains(f));
    let looks = looks || lists(qm_schema::faction::vanilla::WEAPON_LOOKS_FEATURE);
    sites()
        .into_iter()
        .filter(|(feature, ..)| lists(feature) || looks && *feature == PARTICLES_FEATURE)
        .map(|(_, id, pattern, payload)| {
            let mut p = regex_patch_times(
                id,
                "QuarterMaster Draw: the game's drawing loops go through QM.Draw",
                TARGET,
                pattern,
                payload,
                1,
            );
            if let (Patch::Regex(r), true) = (&mut p, LAST.contains(&id)) {
                r.priority = Some(MENU_PATCH_PRIORITY + 1);
            }
            p
        })
        .collect()
}
