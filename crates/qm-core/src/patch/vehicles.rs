//! Vehicles: the hook that hands the game's glancing-blow check (a direct anti-tank hit on a
//! Tiger or Churchill glances off half the time unless it comes from behind) to
//! `__qm_veh_struck` in `vehicles_runtime.lua`, so any vehicle can have its own chance. Added
//! when a loaded mod lists `vehicles` in `qm_features`, or an active faction sets a vehicle's
//! deflection. Stats, swaps and the `vehicle_spawned` event need no hook: `QM.Vehicles` wraps
//! the game's functions itself. Overlays and turrets add hooks where the game draws a vehicle, and a hook
//! at each main-gun shot (`vehicle_fired`).

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::VEHICLE_GUNS_FEATURE as GUNS_FEATURE;

/// The feature name a mod lists to get the hook.
pub const FEATURE: &str = "vehicles";

/// (id, target, pattern, payload, times)
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_vehicles_deflect",
        "includes/urb_engine.lua",
        r#"\(veh\.tag ~= "tiger" and veh\.tag ~= "churchill"\) or randNbr\(100\) > 50 or shooterBehind\(veh, (player\.explosions\[#player\.explosions\]\.dad)\)"#,
        r#"__qm_veh_struck(veh, ${1})"#,
        1,
    ),
    // A rifle or machine-gun hit: a vehicle's small_arms_kill is asked first...
    (
        "qm_vehicles_small_arms_kill",
        "includes/urb_engine.lua",
        r#"function vehicleHitBySmallArms\(shooter, vehicle, secondary\)"#,
        "function vehicleHitBySmallArms(shooter, vehicle, secondary)\n  if __qm_small_arms_kill(vehicle) then return end",
        1,
    ),
    // ...the Goliath's own roll reads its number...
    (
        "qm_vehicles_goliath_kill",
        "includes/urb_engine.lua",
        r#"if\(vehicle\.tag == "goliath"\) then(\s*)if\(randNbr\(100\) < 25\) then"#,
        r#"if(vehicle.tag == "goliath") then${1}if(__qm_veh_chance(vehicle, "qmSmallArmsKill", 25)) then"#,
        1,
    ),
    // ...and so does the roll to hit a soft-skinned vehicle's crew.
    (
        "qm_vehicles_crew_hit",
        "includes/urb_engine.lua",
        r#"if\(randNbr\(100\)< 25 \+ \(shooter\.softSkinBonus/10\)\) then"#,
        r#"if(__qm_veh_chance(vehicle, "qmCrewHit", 25, shooter.softSkinBonus/10)) then"#,
        1,
    ),
];

/// (id, target, pattern, payload, times): a vehicle drops one of its unnamed soldiers (the
/// deuce a grunt, the FFI car a resistance fighter, an Axis truck a soldier, any other Allied
/// vehicle no one); `__qm_dismount` makes him first when the vehicle has `dismounts`.
pub const DISMOUNT_SITE: (&str, &str, &str, &str, usize) = (
    "qm_vehicles_dismount",
    "includes/ai.lua",
    r#"(--spawn a rando[ \t]*\r?\n)([ \t]*)if\(player\.deployedVehicles\[i\]\.faction == "axis"\) then"#,
    "${1}${2}if __qm_dismount(player.deployedVehicles[i]) then\n${2}elseif(player.deployedVehicles[i].faction == \"axis\") then",
    1,
);

/// The vehicle numbers that are chances the game rolls in its code (the hooks read them).
const CHANCES: [&str; 2] = ["small_arms_kill", "crew_hit"];

/// The feature name for vehicle variants: the drawing hook.
pub const VARIANTS_FEATURE: &str = "vehicle_variants";

/// (id, target, pattern, payload, times): the game draws a vehicle's parts by its tag
/// (`_G[soldier.tag.."Body"]` ...); `__qm_art` (art_runtime.lua) gives a variant's, named by
/// its `qmArt`, and the tag's for a part it lacks. The body is looked up once (a priest with no
/// gun then swaps in the game's `priestBody2`).
pub const VARIANT_SITE: (&str, &str, &str, &str, usize) = (
    "qm_vehicles_variant_art",
    "includes/drawFiles.lua",
    r#"_G\[soldier\.tag\.\.("(?:Body|Driver|Turret|Gunner|SecondTurretGunner|SecondTurret|Module)"(?:\.\.soldier\.(?:secondTurret|module))?)\]"#,
    r#"__qm_art(soldier, ${1})"#,
    31,
);

/// (id, target, pattern, payload, times): a vehicle whose gun is fixed in the hull (`fixed_gun`)
/// has no turret for the game's code; its turret's image is still drawn, pointing as the hull does.
pub const FIXED_GUN_SITE: (&str, &str, &str, &str, usize) = (
    "qm_vehicles_fixed_gun",
    "includes/drawFiles.lua",
    r"if\(soldier\.turret > 0\) then",
    "if(soldier.turret > 0 or __qm_fixed_turret(soldier)) then",
    1,
);

/// The feature name for overlays: the drawing hooks, and the shot hook for `when = "firing"`.
pub const OVERLAYS_FEATURE: &str = "vehicle_overlays";

/// The feature name for the shot hooks alone: the `vehicle_fired` event and `fires`.
pub const SHOTS_FEATURE: &str = "vehicle_shots";

/// The feature name for turrets: they are drawn through the overlays' hooks.
pub const TURRETS_FEATURE: &str = "vehicle_turrets";

/// (id, target, pattern, payload, times): where the drawing code draws a vehicle, the
/// overlays are drawn over its body (before the crew and turret), over its turret (before the
/// modules and gunner) and over every vehicle (after the last).
pub const OVERLAY_SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_vehicles_overlays_body",
        "includes/drawFiles.lua",
        r"(\r?\n)([ \t]*)(-- driver first then turret then gunner, exception is the greyhound)",
        r#"${1}${2}if __qm_veh_parts then __qm_veh_parts(soldier, "above_body") end${1}${2}${3}"#,
        1,
    ),
    (
        "qm_vehicles_overlays_turret",
        "includes/drawFiles.lua",
        r"(\r?\n)([ \t]*)(if\(soldier\.module > 0\) then)",
        r#"${1}${2}if __qm_veh_parts then __qm_veh_parts(soldier, "above_turret") end${1}${2}${3}"#,
        1,
    ),
    (
        "qm_vehicles_overlays_top",
        "includes/drawFiles.lua",
        r"(\r?\n)([ \t]*)(--\r?\n[ \t]*-- Damage is resolved when the blast is created\.)",
        r#"${1}${2}if __qm_veh_parts_top then __qm_veh_parts_top() end${1}${2}${3}"#,
        1,
    ),
];

/// (id, target, pattern, payload, times): a vehicle's main-gun shot (a hit or a miss) and its
/// near-miss tracer ask `__qm_veh_fired` first. The shots the game queues instead (a direct hit
/// on a vehicle, the pak36's hit and miss), and the far explosion it queues after a near miss,
/// ask `__qm_veh_queued` with the queued action, which `fires` turns into the game's own empty
/// `crediting` (so a save made before it runs still loads without QuarterMaster).
pub const FIRED_SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_vehicles_fired_explo",
        "includes/urb_engine.lua",
        r"function vehicleMainGunExplo\(veh, tgt, dist\)(\r?\n)",
        "function vehicleMainGunExplo(veh, tgt, dist)${1}  if __qm_veh_fired and __qm_veh_fired(veh, tgt, dist) then return end${1}",
        1,
    ),
    (
        "qm_vehicles_fired_tracer",
        "includes/urb_engine.lua",
        r"function vehicleTracer\(veh, tgt, angle\)(\r?\n)",
        "function vehicleTracer(veh, tgt, angle)${1}  if __qm_veh_fired and __qm_veh_fired(veh, tgt) then return end${1}",
        1,
    ),
    (
        "qm_vehicles_fired_queued",
        "includes/urb_engine.lua",
        r#"(\r?\n)([ \t]*)(player\.delayedAction\[#player\.delayedAction\]\.action = "(?:ATdirectHit|pak36Hit|pak36Miss)"\r?\n[ \t]*player\.delayedAction\[#player\.delayedAction\]\.timer = [^\r\n]*\r?\n[ \t]*player\.delayedAction\[#player\.delayedAction\]\.arg1 = veh\r?\n[ \t]*player\.delayedAction\[#player\.delayedAction\]\.arg2 = [^\r\n]*)"#,
        "${1}${2}${3}${1}${2}if __qm_veh_queued then __qm_veh_queued(veh, player.delayedAction[#player.delayedAction]) end",
        5,
    ),
    (
        "qm_vehicles_fired_far",
        "includes/urb_engine.lua",
        r#"(vehicleTracer\(veh, [^\r\n]*\r?\n(?:[ \t]*--[^\r\n]*\r?\n)*[ \t]*player\.delayedAction\[#player\.delayedAction\+1\] = \{\}\r?\n[ \t]*player\.delayedAction\[#player\.delayedAction\]\.action = "distantHitEffects"(\r?\n)([ \t]*)player\.delayedAction\[#player\.delayedAction\]\.timer = [^\r\n]*)"#,
        "${1}${2}${3}if __qm_veh_queued then __qm_veh_queued(veh, player.delayedAction[#player.delayedAction]) end",
        6,
    ),
];

/// The hooks: the deflection one when a loaded mod lists `vehicles`, `guided_ordnance` or
/// `loiter_ordnance`, or an active faction sets a deflection or has a top-attack round or a drone; the drawing one when a mod lists `vehicle_variants` or an active faction
/// has variants; the dismount one when a mod lists `vehicles` or a faction vehicle or variant
/// has dismounts.
pub fn build_vehicle_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let mut out = Vec::new();
    let asked = mods.iter().any(|m| m.features.contains(FEATURE));
    // A faction's own hooks: deflection or a chance in 100 on one of its vehicles.
    let hooked = |t: &qm_schema::faction::ResolvedVehicleTweak| {
        t.deflect.is_some()
            || t.deflect_behind.is_some()
            || CHANCES
                .iter()
                .any(|c| t.stats.contains_key(*c) || t.scale.contains_key(*c))
    };
    let faction = active.iter().any(|lf| {
        lf.faction.vehicles.iter().any(|v| hooked(&v.tweak))
            || lf.faction.vehicle_variants.iter().any(|v| hooked(&v.tweak))
    });
    // A top-attack round skips the glancing blows: guided ordnance and drones (which dive on
    // top) take the same hook.
    let guided = mods.iter().any(|m| {
        m.features
            .contains(qm_schema::faction::vanilla::GUIDED_FEATURE)
            || m.features
                .contains(qm_schema::faction::vanilla::LOITER_FEATURE)
    }) || active.iter().any(|lf| {
        lf.faction
            .ordnance
            .iter()
            .any(|o| o.kind == "loiter" || o.guided.as_ref().is_some_and(|g| g.top_attack))
    });
    if asked || faction || guided {
        out.extend(SITES.iter().map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Vehicles: per vehicle, how often an anti-tank hit glances off and what a rifle hit does",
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
    // Overlays: a mod that lists them, or a faction vehicle or variant that has them. Their
    // `firing` and the vehicle_fired event take the shot hook.
    let overlays = mods.iter().any(|m| m.features.contains(OVERLAYS_FEATURE))
        || active.iter().any(|lf| {
            lf.faction.vehicles.iter().any(|v| v.overlays.is_some())
                || lf
                    .faction
                    .vehicle_variants
                    .iter()
                    .any(|v| v.overlays.is_some())
        });
    // Turrets are drawn at the same places.
    let turrets = mods.iter().any(|m| m.features.contains(TURRETS_FEATURE))
        || active.iter().any(|lf| {
            lf.faction.vehicles.iter().any(|v| v.turrets.is_some())
                || lf
                    .faction
                    .vehicle_variants
                    .iter()
                    .any(|v| v.turrets.is_some())
        });
    if overlays || turrets {
        out.extend(
            OVERLAY_SITES
                .iter()
                .map(|(id, target, pattern, payload, times)| {
                    regex_patch_times(
                        id,
                        "QuarterMaster Vehicles: overlays and turrets drawn on a vehicle",
                        target,
                        pattern,
                        payload,
                        *times,
                    )
                }),
        );
    }
    // fires on a faction vehicle or variant takes the shot hooks too.
    let fires = active.iter().any(|lf| {
        lf.faction.vehicles.iter().any(|v| v.fires.is_some())
            || lf
                .faction
                .vehicle_variants
                .iter()
                .any(|v| v.fires.is_some())
    });
    if overlays || fires || mods.iter().any(|m| m.features.contains(SHOTS_FEATURE)) {
        out.extend(
            FIRED_SITES
                .iter()
                .map(|(id, target, pattern, payload, times)| {
                    regex_patch_times(
                        id,
                        "QuarterMaster Vehicles: a vehicle's main-gun shot (vehicle_fired)",
                        target,
                        pattern,
                        payload,
                        *times,
                    )
                }),
        );
    }
    // dismounts: a mod that sets vehicles (qm.toml or Lua), or a faction vehicle or variant
    // that has them.
    let dismounts = asked
        || active.iter().any(|lf| {
            lf.faction.vehicles.iter().any(|v| v.dismounts.is_some())
                || lf
                    .faction
                    .vehicle_variants
                    .iter()
                    .any(|v| v.dismounts.is_some())
        });
    if dismounts {
        let (id, target, pattern, payload, times) = DISMOUNT_SITE;
        out.push(regex_patch_times(
            id,
            "QuarterMaster Vehicles: the soldiers a vehicle drops are its dismounts",
            target,
            pattern,
            payload,
            times,
        ));
    }
    // fixed_gun: a mod that lists `vehicle_guns`, or a faction vehicle or variant that has it.
    if mods.iter().any(|m| m.features.contains(GUNS_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .vehicles
                .iter()
                .any(|v| v.tweak.fixed_gun == Some(true))
                || lf
                    .faction
                    .vehicle_variants
                    .iter()
                    .any(|v| v.tweak.fixed_gun == Some(true))
        })
    {
        let (id, target, pattern, payload, times) = FIXED_GUN_SITE;
        out.push(regex_patch_times(
            id,
            "QuarterMaster Vehicles: a gun fixed in the hull",
            target,
            pattern,
            payload,
            times,
        ));
    }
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

    /// The fixed gun's hook fits the one place the game draws a turret, for a mod that lists
    /// `vehicle_guns` only.
    #[test]
    fn fixed_gun_hook_fits_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [GUNS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_vehicle_patches(&[meta], &[]);
        let [Patch::Regex(p)] = patches.as_slice() else {
            panic!("one regex patch")
        };
        let target = FIXED_GUN_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        assert!(build_vehicle_patches(&[ModMeta::default()], &[]).is_empty());
    }

    /// The hook matches the game's code once.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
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
        assert_eq!(
            patches.len(),
            SITES.len() + 1,
            "the hooks and the dismount hook"
        );
        let expect = [
            "if(__qm_veh_struck(veh, player.explosions[#player.explosions].dad) or tag == \"howitzerExplosion\"",
            "function vehicleHitBySmallArms(shooter, vehicle, secondary)\n  if __qm_small_arms_kill(vehicle) then return end",
            "if(__qm_veh_chance(vehicle, \"qmSmallArmsKill\", 25)) then",
            "if(__qm_veh_chance(vehicle, \"qmCrewHit\", 25, shooter.softSkinBonus/10)) then",
        ];
        for ((patch, (id, target, ..)), want) in patches.iter().zip(SITES).zip(expect) {
            let Patch::Regex(p) = patch else {
                panic!("{id} is a regex patch")
            };
            let text =
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{id}: {:?}", entry.warnings);
            let out = rope.to_string();
            assert!(out.contains(want), "{id}");
        }
        // The dismount hook: the one place a vehicle drops a rider asks __qm_dismount first,
        // and the game's own sides follow as an elseif chain.
        let Patch::Regex(p) = &patches[SITES.len()] else {
            panic!("a regex patch")
        };
        let target = DISMOUNT_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, DISMOUNT_SITE.4, "{:?}", entry.warnings);
        let out = rope.to_string().replace("\r\n", "\n");
        let at = out
            .find("if __qm_dismount(player.deployedVehicles[i]) then\n")
            .expect("the dismount hook");
        let after = &out[at..];
        let next = after.lines().nth(1).unwrap().trim();
        assert_eq!(
            next,
            r#"elseif(player.deployedVehicles[i].faction == "axis") then"#
        );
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
        assert!(out.contains(r#"__qm_art(soldier, "Body")"#));
        assert!(out.contains(r#"__qm_art(soldier, "SecondTurret"..soldier.secondTurret)"#));
        assert!(out.contains(r#"__qm_art(soldier, "Module"..soldier.module)"#));
        assert!(!out.contains(r#"_G[soldier.tag.."Turret"]"#));
        assert!(!out.contains(r#"_G[soldier.tag.."SecondTurret"#));
        assert!(
            out.contains(r#"_G[soldier.tag.."_"..soldier.state]"#),
            "soldiers are left"
        );
    }

    /// The overlay hooks: each drawing site and shot site matches once, also over the variant
    /// drawing hook, and a mod that lists only vehicle_shots gets the shot hooks.
    #[test]
    fn overlay_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [OVERLAYS_FEATURE.to_string(), VARIANTS_FEATURE.to_string()]
                .into_iter()
                .collect(),
            ..ModMeta::default()
        };
        let patches = build_vehicle_patches(&[meta], &[]);
        assert_eq!(
            patches.len(),
            OVERLAY_SITES.len() + FIRED_SITES.len() + 2,
            "overlays, shots, the variant drawing hook and the tooltip name"
        );
        let mut files: std::collections::BTreeMap<&str, crop::Rope> = Default::default();
        let targets = OVERLAY_SITES
            .iter()
            .chain(FIRED_SITES)
            .map(|s| s.1)
            .chain([VARIANT_SITE.1, LABEL_SITE.1]);
        for (patch, target) in patches.iter().zip(targets) {
            let Patch::Regex(p) = patch else {
                panic!("a regex patch")
            };
            let rope = files.entry(target).or_insert_with(|| {
                let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap())
                    .into_owned();
                crop::Rope::from(text.as_str())
            });
            let entry = p.apply(target, rope, Path::new("test")).unwrap();
            assert!(entry.matched_count >= 1, "{target}: {:?}", entry.warnings);
        }
        let draw = files["includes/drawFiles.lua"].to_string();
        let at = |s: &str| draw.find(s).unwrap_or_else(|| panic!("{s}"));
        let body = at(r#"__qm_veh_parts(soldier, "above_body")"#);
        let turret = at(r#"__qm_veh_parts(soldier, "above_turret")"#);
        let top = at("__qm_veh_parts_top()");
        assert!(at(r#"__qm_art(soldier, "Body")"#) < body, "over the body");
        assert!(
            body < at("-- driver first then turret then gunner"),
            "under the crew"
        );
        assert!(
            at(r#"__qm_art(soldier, "Turret")"#) < turret,
            "over the turret"
        );
        assert!(
            turret < at("if(soldier.module > 0) then"),
            "under the modules"
        );
        assert!(
            top < at("if(#player.explosions > 0) then"),
            "after every vehicle"
        );
        assert!(at("--greyhound exception") < top);
        let urb = files["includes/urb_engine.lua"].to_string();
        assert!(urb.contains("function vehicleMainGunExplo(veh, tgt, dist)\r\n  if __qm_veh_fired and __qm_veh_fired(veh, tgt, dist) then return end\r\n"));
        assert!(urb.contains("function vehicleTracer(veh, tgt, angle)\r\n  if __qm_veh_fired and __qm_veh_fired(veh, tgt) then return end\r\n"));
        // Each queued shot (two direct hits, the pak36's hit and two misses) and each far
        // explosion after a tracer (six) asks, right after its target is set.
        let queued = "if __qm_veh_queued then __qm_veh_queued(veh, player.delayedAction[#player.delayedAction]) end";
        assert_eq!(urb.matches(queued).count(), 11);
        for (shot, n) in [("ATdirectHit", 2), ("pak36Hit", 1), ("pak36Miss", 2)] {
            let after = urb
                .split(&format!(".action = \"{shot}\""))
                .skip(1)
                .filter(|rest| {
                    let lines: Vec<&str> = rest.lines().take(5).collect();
                    lines[3]
                        .trim_start()
                        .starts_with("player.delayedAction[#player.delayedAction].arg2 = ")
                        && lines[4].trim() == queued
                })
                .count();
            assert_eq!(after, n, "{shot}");
        }
        let far = urb
            .split(".action = \"distantHitEffects\"")
            .skip(1)
            .filter(|rest| rest.lines().nth(2).is_some_and(|l| l.trim() == queued))
            .count();
        assert_eq!(
            far, 6,
            "every far explosion after a tracer, not the barrage's"
        );

        let shots = ModMeta {
            id: "example_mod".into(),
            features: [SHOTS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_vehicle_patches(&[shots], &[]);
        assert_eq!(patches.len(), FIRED_SITES.len(), "only the shot hooks");
    }

    /// Each vehicle's `<tag>Explo` leaves the wreck `vanilla::wreck_left` names, and the
    /// runtime's `V.HUSKS` holds the same shared wrecks.
    #[test]
    fn shared_wrecks_fit_the_games_code() {
        use qm_schema::faction::{vanilla, Side};
        let base = qm_schema::dev_decompile!();
        let Ok(urb) = std::fs::read_to_string(base.join("includes/urb_engine.lua")) else {
            eprintln!("skipping: decompiled game sources not found");
            return;
        };
        let husk =
            regex::Regex::new(r#"\.name = (veh\.tag\.\."_husk"|"[A-Za-z0-9]+_husk")"#).unwrap();
        for tag in [Side::Allied, Side::Axis]
            .into_iter()
            .flat_map(|s| vanilla::vehicles(s).iter())
        {
            let head = format!("function {tag}Explo(veh, explo)");
            let Some(at) = urb.find(&head) else {
                panic!("{tag}: no {head}")
            };
            let body = &urb[at + head.len()..];
            let end = body.find("\nfunction ").unwrap_or(body.len());
            let left: std::collections::BTreeSet<String> = husk
                .captures_iter(&body[..end])
                .map(|c| {
                    let m = c.get(1).unwrap().as_str();
                    if m.starts_with("veh.tag") {
                        format!("{tag}_husk")
                    } else {
                        m.trim_matches('"').to_string()
                    }
                })
                .collect();
            assert_eq!(
                left.into_iter().collect::<Vec<_>>(),
                vanilla::wreck_left(tag).into_iter().collect::<Vec<_>>(),
                "{tag}"
            );
        }
        let runtime = include_str!("vehicles_runtime.lua");
        for (tag, g) in vanilla::SHARED_WRECKS {
            assert!(
                runtime.contains(&format!("{tag} = \"{g}\"")),
                "V.HUSKS has {tag}"
            );
        }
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

-- Settling: a vehicle on top of another moves to the nearest clear spot; on a map type's road
-- along the map it comes onto the road, a convoy one behind another, back the way it came.
do
  local keep = player.deployedVehicles
  local a = {{ x = 300, y = 300, faction = "allied" }}
  local b = {{ x = 310, y = 320, faction = "allied", targety = 320 }}
  player.deployedVehicles = {{ a }}
  check(V.settle(a) == false and a.x == 300 and a.y == 300, "alone: it stays")
  player.deployedVehicles = {{ a, b }}
  check(V.settle(b) == true and b.x == 310 and b.y == 410 and b.targety == 410, "on another: the nearest clear spot: " .. b.x .. "," .. b.y)
  -- A gun the game spawns at a spot it gives (a turret on its Tobruk) stays there.
  spawnR35(305, 305)
  local r = player.deployedVehicles[#player.deployedVehicles]
  check(r.tag == "r35" and r.x == 305 and r.y == 305 and V.fixed(r), "a turret stays on its spot: " .. r.x .. "," .. r.y)
  table.remove(seen)
  QM.Maps = QM.Maps or {{}}
  player.qmMapType, player.qmRoadsAlong = "x:street", {{ {{ 0, 5000, 360 }} }}
  local c = {{ x = 900, y = 600, faction = "axis" }}
  local d = {{ x = 900, y = 380, faction = "axis" }}
  player.deployedVehicles = {{ a, b, c }}
  check(V.settle(c) == true and c.x == 900 and c.y == 360, "onto the road: " .. c.x .. "," .. c.y)
  player.deployedVehicles = {{ a, b, c, d }}
  check(V.settle(d) == true and d.x == 1160 and d.y == 360, "behind it on the road, the way it came: " .. d.x .. "," .. d.y)
  -- A bending road comes in stretches: the one under the vehicle, not one 400 away.
  player.qmRoadsAlong = {{ {{ 0, 100, 300 }}, {{ 100, 200, 340 }}, {{ 200, 300, 380 }}, {{ 300, 400, 420 }} }}
  local e = {{ x = 350, y = 600, faction = "axis" }}
  player.deployedVehicles = {{ e }}
  check(V.settle(e) == true and e.y == 420, "onto its own stretch of a bending road: " .. e.x .. "," .. e.y)
  player.qmMapType, player.qmRoadsAlong = nil, nil
  player.deployedVehicles = keep
end
V.ROOM = {{ 0, 0 }}  -- the tests below put vehicles where they like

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
check(V.get("bike").swap.r35 == 1 and V.get("kubel") == nil, "get: a swap alone, and nothing set")

-- One the game holds back: nothing comes, and the game's next lines have a vehicle of their own.
do
  local last = player.deployedVehicles[#player.deployedVehicles]
  local kubel, tiger = spawnKubel, spawnTiger
  spawnPuma = function() end
  V.swap("bike", "puma")
  n = #player.deployedVehicles
  spawnBike()
  local v = player.deployedVehicles[#player.deployedVehicles]
  check(v ~= last and #player.deployedVehicles == n + 1 and v.qmGone, "held back: one for the game to change")
  vehicleCleanup()
  check(#player.deployedVehicles == n and player.deployedVehicles[n] == last, "and gone by the next cleanup")
  check(V.spawn("bike", 500, 300) == nil, "spawn: none came")
  vehicleCleanup()
  -- A Tiger sent early sends a bike of its own: one bike, not one for the other without end.
  spawnTiger = function() spawnBike() end
  V.swap("bike", "tiger")
  spawnBike()
  check(#player.deployedVehicles == n + 1 and player.deployedVehicles[n + 1].tag == "bike" and not player.deployedVehicles[n + 1].qmGone, "a held back Tiger is a bike")
  spawnKubel, spawnTiger = kubel, tiger
end

-- spawn(), and qm.toml through QM.Data.
V.swap("bike", nil)
local b = V.spawn("bike", 500, 300)
check(b and b.tag == "bike" and b.x == 500 and b.y == 300, "spawn")
QM.Data.apply("example_mod", {{ vehicles = {{ kubel = {{ stats = {{ health = 80 }}, call_signs = {{ "Fritz" }} }} }} }})
spawnKubel()
local k = player.deployedVehicles[#player.deployedVehicles]
check(k.health == 80 and k.callSign == "Fritz", "qm.toml")
check(V.get("kubel").stats.health == 80, "get")

-- Rifle hits: small_arms_kill and crew_hit, rolled as the game rolls (randNbr(100) < chance).
V.set("deuce", {{ stats = {{ small_arms_kill = 3 }} }})
V.set("jeep", {{ stats = {{ crew_hit = 60 }}, scale = {{ small_arms_kill = 2 }} }})
local deuce = new("deuce", "allied")
local jeep = new("jeep", "allied")
local gol = new("goliath", "axis")
check(deuce.qmSmallArmsKill == 3 and deuce.qmCrewHit == nil, "a set chance is kept on the vehicle")
check(jeep.qmCrewHit == 60 and jeep.qmSmallArmsKill == 0, "scale of the game's 0 is 0")
local real = randNbr
local seed = 0
randNbr = function(n) seed = (seed * 1103515245 + 12345) % 2147483648 return seed % n + 1 end
local kills = 0
for i = 1, 1000 do
  deuce.health = 300
  if __qm_small_arms_kill(deuce) then kills = kills + 1 check(deuce.health == 0, "a kill zeroes health") end
end
check(kills >= 10 and kills <= 40, "about 2 in 100 (randNbr < 3) of 1000: " .. kills)
check(not __qm_small_arms_kill(gol), "the Goliath rolls in the game's code")
check(not __qm_small_arms_kill(jeep), "0: never")
local hits = 0
for i = 1, 1000 do if __qm_veh_chance(jeep, "qmCrewHit", 25, 0) then hits = hits + 1 end end
check(hits >= 540 and hits <= 640, "crew_hit 60 of 1000: " .. hits)
randNbr = real
roll = 24
check(__qm_veh_chance(gol, "qmSmallArmsKill", 25) == true, "the game's 25: a 24 comes up")
roll = 25
check(__qm_veh_chance(gol, "qmSmallArmsKill", 25) == false, "the game's 25: a 25 does not")
check(__qm_veh_chance(jeep, "qmCrewHit", 25, 50) == true, "60 plus a bonus of 50 always")
gol.qmSmallArmsKill = 100
roll = 100
check(__qm_veh_chance(gol, "qmSmallArmsKill", 25) == true, "100 always")

-- Dismounts: a count fills the unnamed seats and keeps the player's soldiers; each one out is
-- made by the unit's maker beside the vehicle.
local made = {{}}
function createGrunt(x, y, spec) made[#made + 1] = {{ "grunt", x, y }} end
function createGI(x, y, spec) made[#made + 1] = {{ "base", x, y }} end
V.set("halfTrack", {{ dismounts = {{ unit = "grunt", count = {{ 4, 6 }} }} }})
roll = 2
local ht = new("halfTrack", "allied", {{ x = 400, y = 300, passengers = {{ 7, 1 }}, maxPassengers = 2 }})
check(ht.qmDismount == "grunt", "the unit is kept on the vehicle")
check(#ht.passengers == 6 and ht.passengers[1] == 7 and ht.passengers[2] == 1 and ht.passengers[6] == 1, "a named rider kept, 4 + 2 - 1 = 5 unnamed: " .. #ht.passengers)
check(ht.maxPassengers == 6, "room for them: " .. tostring(ht.maxPassengers))
check(__qm_dismount(ht) == true and made[1][1] == "grunt" and made[1][2] == 428 and made[1][3] == 328, "a grunt gets out beside it")
check(V.get("halfTrack").dismounts.unit == "grunt", "get")
-- No count: the game's seats stay; qm.toml through QM.Data.
QM.Data.apply("example_mod", {{ vehicles = {{ deuce = {{ dismounts = {{ unit = "base" }} }} }} }})
local dc = new("deuce", "allied", {{ passengers = {{ 1, 1 }} }})
check(#dc.passengers == 2 and dc.qmDismount == "base", "no count: the game's seats")
check(__qm_dismount(dc) == true and made[2][1] == "base", "qm.toml dismounts")
-- None set, an unknown unit, a bad count: the game's own.
check(__qm_dismount(jeep) == false, "no dismounts: the game's own")
V.set("jeep", {{ dismounts = {{ unit = "nobody" }} }})
local jp = new("jeep", "allied")
check(__qm_dismount(jp) == false and #made == 2, "an unknown Allied unit: the game's own")
V.set("m8", {{ dismounts = {{ unit = "grunt", count = 0 }} }})
local m8 = new("m8", "allied", {{ passengers = {{ 1 }} }})
check(#m8.passengers == 1 and m8.qmDismount == "grunt", "a count of 0 is left out, the unit kept")
check(V.dismounts_of("grunt", "x") == nil, "a bare string is left out")
-- Axis: any unit QM.Waves knows.
QM.Waves = {{ UNITS = {{ ss = "ss" }}, soldier = function(u, x, y) made[#made + 1] = {{ u, x, y }} return {{}} end }}
V.set("opel", {{ dismounts = {{ unit = "ss", count = 3 }} }})
local op = new("opel", "axis", {{ x = 100, y = 200 }})
check(#op.passengers == 3, "an Axis truck filled: " .. #op.passengers)
check(__qm_dismount(op) == true and made[3][1] == "ss" and made[3][2] == 230, "an SS man gets out")
V.set("opel", {{ dismounts = {{ unit = "panzergrenadier" }} }})
local op2 = new("opel", "axis")
check(__qm_dismount(op2) == false, "an unknown Axis unit: the game's own")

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
