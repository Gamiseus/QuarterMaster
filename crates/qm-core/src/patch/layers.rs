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

/// The hooks for the features the loaded mods list.
pub fn build_layer_patches(mods: &[ModMeta]) -> Vec<Patch> {
    sites()
        .into_iter()
        .filter(|(feature, ..)| mods.iter().any(|m| m.features.contains(*feature)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn meta(features: &[&str]) -> ModMeta {
        ModMeta {
            id: "example_mod".into(),
            features: features.iter().map(|f| f.to_string()).collect(),
            ..ModMeta::default()
        }
    }

    const ALL: [&str; 3] = [DECALS_FEATURE, PARTICLES_FEATURE, DRAW_LAYERS_FEATURE];

    fn game() -> Option<String> {
        let file = qm_schema::dev_decompile!().join(TARGET);
        let bytes = std::fs::read(&file).ok();
        if bytes.is_none() {
            eprintln!("skipping: decompiled game sources not found");
        }
        bytes.map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// The patches of `text`'s file put in by priority, each as often as it says.
    fn apply(text: &str, mut patches: Vec<Patch>) -> String {
        let priority = |p: &Patch| match p {
            Patch::Regex(p) => p.priority.unwrap_or_default(),
            _ => panic!("a regex patch"),
        };
        patches.sort_by_key(priority);
        let mut rope = crop::Rope::from(text);
        for p in &patches {
            let Patch::Regex(p) = p else { unreachable!() };
            if !matches!(&p.target, crate::patch::Target::Single(t) if t == TARGET) {
                continue;
            }
            let entry = p.apply(TARGET, &mut rope, Path::new("test")).unwrap();
            assert_eq!(
                entry.matched_count,
                p.times.unwrap(),
                "{:?}: {:?}",
                p.id,
                entry.warnings
            );
        }
        rope.to_string()
    }

    /// The hooks of the other features that change the same file.
    fn others() -> Vec<Patch> {
        let mods = [meta(&[
            "unit_art",
            "held_launchers",
            "camera",
            "tall_maps",
            "vehicle_overlays",
            "vehicle_variants",
            "vehicle_guns",
            "civilians",
            "aircraft_ordnance",
            "ordnance",
            "zones",
            "weapon_poses",
        ])];
        // Those the loader puts in at the menus' priority.
        let mut late = crate::patch::civilians::build_civilian_patches(&mods, false);
        late.extend(crate::patch::ordnance::build_air_patches(&mods, false));
        late.extend(crate::patch::zones::build_zone_patches(&mods));
        for p in &mut late {
            let Patch::Regex(p) = p else { panic!() };
            p.priority = Some(MENU_PATCH_PRIORITY);
        }
        late.extend(crate::patch::art::build_art_patches(&mods, &[]));
        late.extend(crate::patch::camera::build_camera_patches(&mods));
        late.extend(crate::patch::vehicles::build_vehicle_patches(&mods, &[]));
        late.extend(crate::patch::weapons::build_weapon_patches(&mods, &[]));
        late
    }

    /// Each loop is wrapped once, whole: what follows it in the game's file stays outside. The
    /// same beside the hooks of every other feature in that file.
    #[test]
    fn hooks_fit_the_games_code() {
        let Some(game) = game() else { return };
        let patches = build_layer_patches(&[meta(&ALL)]);
        assert_eq!(patches.len(), sites().len());
        let plain = apply(&game, patches);
        let mut beside = others();
        beside.extend(build_layer_patches(&[meta(&ALL)]));
        let beside = apply(&game, beside);
        for text in [&plain, &beside] {
            let after = |open: &str, next: &str| {
                let at = text.find(open).expect(open);
                let close = text[at..].find("end)").unwrap() + at;
                let follows = text[at..].find(next).unwrap() + at;
                assert!(close < follows, "{open}: the wrap ends before {next}");
            };
            for (layer, next) in [
                ("decals", "if not Mazocore.active(player) then"),
                (
                    "particles",
                    "for i, circle in ipairs(player.waterCircles) do",
                ),
                ("top_particles", "if landingTime then"),
                ("soldiers", "ipairs(player.neutrals)"),
                ("animals", "local foo = 0"),
                (
                    "vehicles",
                    "-- Damage is resolved when the blast is created.",
                ),
                ("planes", "if(lightningFlash == 1) then"),
            ] {
                after(&format!("__qm_layer(\"{layer}\", function()"), next);
            }
            let decals = text.find("__qm_layer(\"decals\"").unwrap();
            assert!(text[decals..decals + 600].contains("draw(frame, deco.x"));
            assert!(!text.contains("i == recruitmentTarget"));
            assert!(text.contains("Landing.passenger(player.bgx,troop,__qm_troop_index(troop,i))"));
            let at = |s: &str| text.find(s).expect(s);
            let sky = at("__qm_place(\"sky\")");
            assert!(at("for n=1, #player.forest, 1 do") < sky);
            assert!(sky < at("if(#player.topParticles > 0) then"));
            assert!(at("draw(nightSky") < at("__qm_place(\"lights\")"));
            assert!(at("__qm_place(\"lights\")") < at("if #player.textCue > 0 then"));
        }
        let at = |s: &str| beside.find(s).expect(s);
        assert!(at("__qm_zones_draw() end") < at("__qm_place(\"sky\")"));
        assert!(beside.contains(
            "__qm_flat(false) if __qm_air_draw then __qm_air_draw() end __qm_layer(\"planes\""
        ));
        let vehicles = at("__qm_layer(\"vehicles\"");
        assert!(vehicles < at("__qm_veh_parts_top()"));
        assert_eq!(build_layer_patches(&[meta(&[DECALS_FEATURE])]).len(), 1);
        assert_eq!(build_layer_patches(&[meta(&[PARTICLES_FEATURE])]).len(), 3);
        assert!(build_layer_patches(&[ModMeta::default()]).is_empty());
    }

    /// The wrapped file still compiles: each loop is a function body.
    #[test]
    fn wrapped_file_compiles() {
        let Some(game) = game() else { return };
        let Some(lua) = ["luajit", "lua5.1", "lua"]
            .into_iter()
            .find(|exe| std::process::Command::new(exe).arg("-v").output().is_ok())
        else {
            eprintln!("skipping: needs a Lua interpreter");
            return;
        };
        let mut patches = others();
        patches.extend(build_layer_patches(&[meta(&ALL)]));
        let text = apply(&game, patches);
        let path = std::env::temp_dir().join(format!("qm_layers_{}.lua", std::process::id()));
        std::fs::write(&path, &text).unwrap();
        let check = format!(
            "local f, e = loadfile([[{}]]) if not f then print(e) os.exit(1) end print('ok')",
            path.display()
        );
        let out = std::process::Command::new(lua)
            .arg("-e")
            .arg(&check)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
