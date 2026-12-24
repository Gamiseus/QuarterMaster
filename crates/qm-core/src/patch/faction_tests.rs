use super::*;
use crate::patch::loader::{load_patches_new, STEAM_SAFETY_PAYLOAD};
use std::process::Command;
use tempfile::TempDir;

/// Writes files whose content is their own relative path, so the Lua harness can tell which
/// file ended up where.
fn put(root: &Path, files: &[&str]) {
    for f in files {
        let p = root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, f.as_bytes()).unwrap();
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

const RED_ARMY: &str = r#"#:schema ../schemas/faction.schema.json
schema = 1
id = "red_army"
name = "Red Army"
replaces = "allied"
side_name = "Soviet"

[units.base]
folder = "units/base"

[units.sarge]
copy_from = "base"

[[weapons]]
reskin = "m1"
description = "Mosin-Nagant \"M91/30\".\nBolt action."
top_sprite = "weapons/mosin_top.png"
sound = "weapons/mosin"
stats = { action = "bolt", ammo = 5, maxAmmo = 5, damage = 110 }

[[weapons]]
tag = "pps43"
based_on = "m3"
name = "PPS-43"
sound = "weapons/pps43"
mag_sprite = "weapons/pps43_mag.png"
stats = { maxAmmo = 35 }
loot_side = "allied"

[[weapons]]
reskin = "svt40"
sound = "springfieldSound"
mag_sprite = "ppshMag"

[spawn_swap]
tommy = "ppsh41"

[pools.grunt]
remove = ["springfield"]
add = ["pps43"]

[classes.rifle]
name = "Rifleman"
description = "Strelok."
start_weapon = "m1"
unlocks = ["svt40", "ppsh41", "pps43"]

[classes.gunner]
name = "Machine Gunner"
start_weapon = "pps43"
bonus = { speed = -5, detect_range = 2.0, max_health = 10 }

[names]
last = ["Ivanov", "Petrov"]
vehicles = ["Za Rodinu"]

[voices]
folder = "voices"
map = { hurt = "alliedHurt" }

[text]
mouseOverLightSpec = "Scout, fast."

[ranks]
soldier = ["Krasnoarmeyets", "Yefreitor"]
cadet = "Kursant"

[sprites]
rank_1 = { file = "misc/rank_1.png", size = [18, 22] }
spec_rifle = { scale = 0.5 }

[[vehicles]]
reskin = "sherman"
name = "T-34/76"
body = "vehicles/t34/body.png"
debris = "vehicles/t34/debris"
call_signs = ["Za Stalina"]

[sound_lines.hurt]
files = [{ file = "voices/contact2.wav", weight = 2 }]
replaces = ["alliedHurt"]

[hooks]
lua = "hooks.lua"
"#;

const HOOKS: &str = r#"
local H = {}
function H.on_enable(info) _G.TEST_HOOK_ENABLED = info.id end
function H.on_weapon_created(weapon, tag) _G.TEST_WEAPONS_CREATED = (_G.TEST_WEAPONS_CREATED or 0) + 1 end
return H
"#;

fn red_army_mod(mods: &Path) -> PathBuf {
    let root = mods.join("RedArmy");
    put(
        &root,
        &[
            "units/base/idle.png",
            "units/base/aim.png",
            "weapons/mosin_top.png",
            "weapons/mosin1.wav",
            "weapons/mosin2.wav",
            "weapons/pps43.wav",
            "weapons/pps43_mag.png",
            "voices/contact1.wav",
            "voices/contact2.wav",
            "voices/hurt1.wav",
            "vehicles/t34/body.png",
            "vehicles/t34/debris1.png",
            "vehicles/t34/debris2.png",
            "misc/rank_1.png",
        ],
    );
    write(&root, "faction.toml", RED_ARMY);
    write(&root, "hooks.lua", HOOKS);
    root
}

fn loaded(root: &Path) -> LoadedFaction {
    load_mod_faction("redarmy", 50, root)
        .into_iter()
        .next()
        .expect("faction loads")
}

#[test]
fn lua_literals_escape_and_keep_utf8() {
    let v = serde_json::json!({
        "s": "a \"q\" \\ b\nc\r\t\u{1}",
        "u": "Ivanov · Petrov",
        "n": 3,
        "f": 1.5,
        "list": [1, "x", true, null],
        "nested": { "k": false },
        "skip": null
    });
    let mut out = String::new();
    to_lua(&v, &mut out);
    assert!(out.contains(r#"["s"]="a \"q\" \\ b\nc\r\t\001""#), "{out}");
    assert!(out.contains("Ivanov · Petrov"));
    assert!(out.contains(r#"["n"]=3,"#) && out.contains(r#"["f"]=1.5,"#));
    assert!(out.contains(r#"{1,"x",true,nil,}"#));
    assert!(!out.contains("skip"));
    assert!(!out.contains('\n'));
}

#[test]
fn no_factions_means_no_patches() {
    assert!(build_faction_patches(&[], None).is_empty());
}

#[test]
fn patches_for_an_active_faction() {
    let dir = TempDir::new().unwrap();
    let lf = loaded(&red_army_mod(dir.path()));
    let patches = build_faction_patches(&[lf], None);
    let ids: Vec<&str> = patches.iter().filter_map(|p| p.id()).collect();
    assert_eq!(
        ids,
        vec![
            "qm_factions_expected",
            "qm_factions",
            "qm_factions_vehicle_label",
            "qm_factions_magazines",
            "qm_factions_tag_sound_player",
            "qm_factions_tag_sound_ai"
        ]
    );
    let Patch::Pattern(expected) = &patches[0] else {
        panic!()
    };
    assert!(expected.payload.contains(r#"["allied"]="red_army""#));
    assert!(expected.payload.contains(r#"["pps43"]=true"#));
    let Patch::Pattern(main) = &patches[1] else {
        panic!()
    };
    assert!(main
        .payload
        .contains("__qm_factions_apply((function() return {"));
    assert!(main
        .payload
        .contains(FACTION_RUNTIME.lines().nth(1).unwrap()));
    assert!(!main.match_indent, "payload must not be re-indented");
}

#[test]
fn loader_picks_up_faction_only_mods() {
    let dir = TempDir::new().unwrap();
    let mods = dir.path();
    red_army_mod(mods);

    // A second Allied faction with higher priority wins; a broken one never loads.
    let other = mods.join("Poles");
    write(
        &other,
        "faction.toml",
        "schema = 1\nid = \"poles\"\nname = \"Polish Army\"\nreplaces = \"allied\"\n",
    );
    write(
        &other,
        "mod.json",
        r#"{"id":"poles","name":"Polish Army","version":"1.0.0","load_priority":90}"#,
    );
    let broken = mods.join("Broken");
    write(&broken, "faction.toml", "schema = 1\nid = \"x\"\nname = \"X\"\nreplaces = \"axis\"\n[[weapons]]\nreskin = \"nope\"\n");

    let patches = load_patches_new(mods).unwrap();
    let main = patches
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => Some(pp),
            _ => None,
        })
        .expect("faction patch");
    assert!(
        main.payload.contains(r#"["id"]="poles""#),
        "higher priority faction wins"
    );
    assert!(!main.payload.contains(r#"["id"]="red_army""#));
    assert!(!main.payload.contains(r#"["id"]="x""#));
}

#[test]
fn zip_faction_mods_are_unpacked() {
    let dir = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let root = red_army_mod(src.path());
    let zip_path = dir.path().join("RedArmy.zip");
    {
        let file = fs::File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts: zip::write::SimpleFileOptions = Default::default();
        for entry in walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if entry.path().is_file() {
                let rel = entry
                    .path()
                    .strip_prefix(src.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                zw.start_file(rel, opts).unwrap();
                std::io::Write::write_all(&mut zw, &fs::read(entry.path()).unwrap()).unwrap();
            }
        }
        zw.finish().unwrap();
    }
    let out = extract_zip_faction(&zip_path).expect("unpacked");
    assert!(out.join("faction.toml").is_file());
    assert!(out.join("units/base/idle.png").is_file());
    let patches = load_patches_new(dir.path()).unwrap();
    assert!(patches.iter().any(|(p, ..)| p.id() == Some("qm_factions")));
}

/// qm.toml's [[ordnance]] and [[explosions]]: compiled by the loader into the mod's data patch,
/// from a folder and from a zip (whose named files are taken out); with an error, left out.
#[test]
fn qm_toml_ordnance_goes_to_the_data_patch() {
    const QM: &str = r#"
[manifest]
version = "1.0.0"

[[explosions]]
id = "big"
frag_radius = 150

[[ordnance]]
id = "m67"
sprite = "grenades/m67.png"
explosion = "big"
replaces = "frag"
"#;
    let data_payload = |patches: &[crate::patch::loader::LoadedPatch]| -> Option<String> {
        patches.iter().find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
    };
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["ordnance_tables"]}"#,
    );
    write(&m, "qm.toml", QM);
    put(&m, &["grenades/m67.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let ids: Vec<_> = loaded
        .iter()
        .map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    let ids = format!("{ids:?} {errs:?}");
    let payload = data_payload(&loaded).unwrap_or_else(|| panic!("data patch: {ids:?}"));
    assert!(payload.contains(r#"["id"]="example_mod:m67""#), "{payload}");
    assert!(
        payload.contains(r#"["explosion"]="example_mod:big""#),
        "{payload}"
    );
    assert!(payload.contains(r#"["frag"]="both""#), "{payload}");
    assert!(
        payload.contains(r#"["root"]=""#) && payload.contains("ExampleMod"),
        "{payload}"
    );
    assert!(
        payload.contains(r#"["fragRadius"]="#),
        "the explosion's numbers: {payload}"
    );

    // From a zip: the sprite is taken out beside it.
    let zdir = TempDir::new().unwrap();
    let zip_path = zdir.path().join("ExampleMod.zip");
    {
        let mut zw = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let opts: zip::write::SimpleFileOptions = Default::default();
        for (name, body) in [
            (
                "ExampleMod/mod.json",
                r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["ordnance_tables"]}"#,
            ),
            ("ExampleMod/qm.toml", QM),
            ("ExampleMod/grenades/m67.png", "png"),
        ] {
            zw.start_file(name, opts).unwrap();
            std::io::Write::write_all(&mut zw, body.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    }
    let payload = data_payload(&load_patches_new(zdir.path()).unwrap()).expect("zip data patch");
    assert!(payload.contains("zip_files/ExampleMod"), "{payload}");
    assert!(zdir
        .path()
        .join("qm/zip_files/ExampleMod/grenades/m67.png")
        .is_file());

    // A missing file: the tables are left out, and the rest of the mod still loads.
    fs::remove_file(m.join("grenades/m67.png")).unwrap();
    write(
        &m,
        "qm.toml",
        &format!(
            "{QM}
[strings]
HEDGEROWS = \"FORESTS\"
"
        ),
    );
    let payload = data_payload(&load_patches_new(dir.path()).unwrap()).expect("data patch");
    assert!(
        !payload.contains("example_mod:m67") && payload.contains("FORESTS"),
        "{payload}"
    );
}

#[test]
fn qm_toml_condition_sprites_reach_the_game_as_paths() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["conditions","condition_sprites"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[conditions.burning_town]
title = "BURNING TOWN"
sprites = { cloud1 = "art/smoke.png", cloud2 = { file = "art/smoke.png", scale = 2 }, cloud3 = "art/gone.png" }
"#,
    );
    put(&m, &["art/smoke.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    assert!(
        payload.contains(r#"["cloud1"]=""#) && payload.contains("ExampleMod/art/smoke.png"),
        "{payload}"
    );
    assert!(payload.contains(r#"["scale"]=2"#), "{payload}");
    // A file that isn't there: that image is left out (the log says so).
    assert!(!payload.contains("gone.png"), "{payload}");
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn qm_toml_campaign_maps_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["campaign_maps"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[campaign]
snow = false

[[campaign.maps]]
where = { steps = [1, 1] }
builder = "ruined"

[[campaign.maps]]
where = { sectors = ["hurtgen_forest"] }
sprites = { bg1 = "art/sand1.png", bg2 = { file = "art/sand1.png", scale = 2 }, bg3 = "art/gone.png" }
"#,
    );
    put(&m, &["art/sand1.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    assert!(
        payload.contains(r#"["campaign"]="#) && payload.contains(r#""ruined""#),
        "{payload}"
    );
    assert!(
        payload.contains(r#"["bg1"]=""#) && payload.contains("ExampleMod/art/sand1.png"),
        "{payload}"
    );
    assert!(payload.contains(r#"["scale"]=2"#), "{payload}");
    assert!(!payload.contains("gone.png"), "{payload}");
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn qm_toml_icon_files_reach_the_game_as_paths() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["perks","abilities","icon_files"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[perks.party_member]
name = "Party Member"
text = "Holds the line."
icon = "icons/party.png"

[perks.slugger]
icon = "perkIcon5"

[abilities.hold]
name = "Hold"
text = "Hold."
icon = "icons/missing.png"
buff = { pin_resist = 100 }
"#,
    );
    put(&m, &["icons/party.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    assert!(
        payload.contains(r#"["icon_file"]=""#) && payload.contains("ExampleMod/icons/party.png"),
        "{payload}"
    );
    assert!(
        payload.contains(r#"["icon"]="perkIcon5""#),
        "an image name stays: {payload}"
    );
    // A file that isn't there: the icon is left out (the log says so), the ability stays.
    assert!(
        !payload.contains("missing.png") && payload.contains(r#"["hold"]="#),
        "{payload}"
    );
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn qm_toml_vehicle_wrecks_reach_the_game_as_paths() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["vehicles","vehicle_wrecks"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[vehicles.m20]
wreck = "vehicles/m20/wreck.png"

[vehicles.churchill]
wreck = "vehicles/missing.png"
deflect = 40
"#,
    );
    put(&m, &["vehicles/m20/wreck.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    assert!(
        payload.contains(r#"["wreck_file"]=""#)
            && payload.contains("ExampleMod/vehicles/m20/wreck.png"),
        "{payload}"
    );
    // A file that isn't there: the wreck is left out, the rest of the entry stays.
    assert!(
        !payload.contains("missing.png") && payload.contains(r#"["deflect"]=40"#),
        "{payload}"
    );
    assert!(!payload.contains(r#"["wreck"]="#), "{payload}");
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn qm_toml_place_images_reach_the_game_as_paths() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["conditions","abilities","placed_objects"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[conditions.logs_line]
title = "LOGS LINE"
text = "Dug in."
place = [{ object = "sandBags", image = "props/logs.png", count = 4, at = "line", line = true }]

[abilities.wall]
name = "WALL"
place = [{ object = "car", destroyed = "props/missing.png" }]

[map]
place = [{ object = "crate", image = "sandBags", at = [1200, 300] }]
"#,
    );
    put(&m, &["props/logs.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    assert!(
        payload.contains(r#"["image_file"]=""#) && payload.contains("ExampleMod/props/logs.png"),
        "{payload}"
    );
    // Its name in saves is the mod's and the file's, not where the mod is installed.
    assert!(
        payload.contains(r#"["image_key"]="example_mod:props/logs.png""#),
        "{payload}"
    );
    // A file that isn't there is left out; a game image's name stays as it is.
    assert!(!payload.contains("missing.png"), "{payload}");
    assert!(payload.contains(r#"["image"]="sandBags""#), "{payload}");
    assert!(payload.contains(r#"["map"]="#), "{payload}");
    assert!(errs.is_empty(), "{errs:?}");
    // An ability's place on the clicked spot needs the click hook.
    assert!(
        loaded
            .iter()
            .any(|(p, ..)| p.id() == Some("qm_ordnance_click")),
        "the click hook"
    );
}

/// A condition's objective reaches the game as data, its target object's image as a path, and
/// the objectives hook is added for a mod that lists the feature.
#[test]
fn qm_toml_objectives_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["conditions","placed_objects","objectives"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[conditions.workshop]
title = "DESTROY THE WORKSHOP"
text = "Blow it up."
objective = { kind = "destroy", target = { object = "car", image = "props/workshop.png", destroyed = "props/gone.png", at = "enemy" } }

[conditions.wounded_man]
title = "WOUNDED MAN"
objective = { kind = "escort", from = "front", target = "start", name = "the wounded" }
"#,
    );
    put(&m, &["props/workshop.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    assert!(errs.is_empty(), "{errs:?}");
    let data = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    for want in [
        r#"["objective"]="#,
        r#"["kind"]="destroy""#,
        r#"["image_key"]="example_mod:props/workshop.png""#,
        "ExampleMod/props/workshop.png",
        r#"["target"]="start""#,
        r#"["name"]="the wounded""#,
    ] {
        assert!(data.contains(want), "{want}: {data}");
    }
    assert!(
        !data.contains("gone.png"),
        "a missing file is left out: {data}"
    );
}

#[test]
fn qm_toml_sprite_variants_reach_the_game_as_map_data() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["map_variants"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[sprites.car]
weight = 1
variants = [
  { file = "props/staff_car.png", destroyed = "props/staff_car_burnt.png" },
  { file = "props/van.png", weight = 2, where = { steps = [10, 30] } },
  { file = "props/missing.png" },
]

[sprites.church]
variants = [{ floor = "props/chapel_floor.png", roof = "props/chapel_roof.png" }]

[sprites.tree3]
size = [40, 40]
variants = [{ file = "props/poplar.png" }]

[sprites.crate1]
variants = [{ floor = "props/staff_car.png" }]
"#,
    );
    put(
        &m,
        &[
            "props/staff_car.png",
            "props/staff_car_burnt.png",
            "props/van.png",
            "props/chapel_floor.png",
            "props/chapel_roof.png",
            "props/poplar.png",
        ],
    );
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    assert!(errs.is_empty(), "{errs:?}");
    let payload = |id: &str| {
        loaded.iter().find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some(id) => Some(pp.payload.clone()),
            _ => None,
        })
    };
    let data = payload("example_mod_data").expect("data patch");
    for want in [
        r#"["map"]="#,
        r#"["variants"]="#,
        r#"["image_key"]="example_mod:props/staff_car.png""#,
        r#"["destroyed_key"]="example_mod:props/staff_car_burnt.png""#,
        r#"["floor_key"]="example_mod:props/chapel_floor.png""#,
        r#"["roof_key"]="example_mod:props/chapel_roof.png""#,
        r#"["image_key"]="example_mod:props/poplar.png""#,
        "ExampleMod/props/van.png",
    ] {
        assert!(data.contains(want), "{want}: {data}");
    }
    // A missing file's variant is left out; a wrong rule's variants too.
    assert!(!data.contains("missing.png"), "{data}");
    assert!(!data.contains(r#"["crate1"]"#), "{data}");
    // The van's where, as written.
    assert!(data.contains(r#"["steps"]={10,30,}"#), "{data}");
    // A size with variants is still a size rule; variants alone are not.
    let sizes = payload("example_mod_sprite_sizes").expect("sprite rules");
    assert!(
        sizes.contains("tree3") && !sizes.contains("car") && !sizes.contains("church"),
        "{sizes}"
    );
}

// ---------------------------------------------------------------------------------------------
// The runtime, run by a real Lua interpreter against vanilla functions from the decompiled game
// ---------------------------------------------------------------------------------------------

fn lua_exe() -> Option<String> {
    for exe in ["luajit", "lua5.1", "lua"] {
        if Command::new(exe).arg("-v").output().is_ok() {
            return Some(exe.to_string());
        }
    }
    None
}

fn decompiled_engine() -> Option<PathBuf> {
    let p = qm_schema::dev_decompile!().join("includes/urb_engine.lua");
    p.is_file().then_some(p)
}

fn run_harness(scenario: &str) -> Option<String> {
    run_harness_with(scenario, None)
}

fn plan_of(extra: &str) -> crate::handshake::LoadOrderPlan {
    serde_json::from_str(&format!(
        r#"{{"profile_id": "p", "generated_at": "t", "enabled_mods": []{extra}}}"#
    ))
    .unwrap()
}

fn run_harness_with(
    scenario: &str,
    plan: Option<&crate::handshake::LoadOrderPlan>,
) -> Option<String> {
    let (Some(lua), Some(engine)) = (lua_exe(), decompiled_engine()) else {
        eprintln!(
            "skipping Lua runtime test: needs a Lua interpreter and the decompiled game sources"
        );
        return None;
    };
    let dir = TempDir::new().unwrap();
    let lf = loaded(&red_army_mod(dir.path()));
    let patches = build_faction_patches(&[lf], plan);
    let payload_of = |id: &str| -> String {
        patches
            .iter()
            .find_map(|p| match p {
                Patch::Pattern(pp) if pp.id.as_deref() == Some(id) => Some(pp.payload.clone()),
                _ => None,
            })
            .unwrap()
    };
    let work = dir.path().join("lua");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("payload.lua"), STEAM_SAFETY_PAYLOAD).unwrap();
    fs::write(
        work.join("expected.lua"),
        payload_of("qm_factions_expected"),
    )
    .unwrap();
    fs::write(work.join("factions.lua"), payload_of("qm_factions")).unwrap();
    // Not under tests/: that folder is git-ignored for the stress test.
    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/faction_harness.lua");
    let out = Command::new(lua)
        .arg(&harness)
        .arg(scenario)
        .arg(&work)
        .arg(&engine)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "harness {scenario} failed:\n{text}");
    assert!(text.contains("HARNESS OK"), "{text}");
    Some(text)
}

#[test]
fn runtime_applies_a_faction() {
    if let Some(out) = run_harness("apply") {
        assert!(!out.contains("ERROR"), "{out}");
    }
}

/// Phase E D83: a pool another mod changed keeps that mod's weapons under the faction.
#[test]
fn runtime_keeps_another_mods_pool_edits() {
    if let Some(out) = run_harness("pools") {
        assert!(!out.contains("FAIL"), "{out}");
    }
}

/// Phase E D78: what a choice gave to another source, the faction leaves alone.
#[test]
fn runtime_leaves_excluded_files_alone() {
    let plan = plan_of(
        r#", "asset_exclusions": {"faction:red_army": ["allied_idle", "top_m1", "shermanBody",
            "sherman_debris2", "sounds/vo/allied/contact1"], "faction:other": ["allied_aim"]}"#,
    );
    if let Some(out) = run_harness_with("excluded", Some(&plan)) {
        assert!(!out.contains("ERROR"), "{out}");
    }
}

#[test]
fn excluded_names_go_into_the_factions_data() {
    let dir = TempDir::new().unwrap();
    let lf = loaded(&red_army_mod(dir.path()));
    let none = faction_data_lua(std::slice::from_ref(&lf), None);
    assert!(!none.contains("excluded"), "no plan, no list");
    let other =
        plan_of(r#", "asset_exclusions": {"faction:other": ["allied_idle"], "redarmy": ["x"]}"#);
    assert_eq!(
        faction_data_lua(std::slice::from_ref(&lf), Some(&other)),
        none,
        "another source's list is not this faction's"
    );
    let plan = plan_of(
        r#", "asset_exclusions": {"faction:red_army": ["allied_idle", "sounds/vo/allied/contact1"]}"#,
    );
    let data = faction_data_lua(std::slice::from_ref(&lf), Some(&plan));
    assert!(
        data.contains(r#"["excluded"]={["allied_idle"]=true,["sounds/vo/allied/contact1"]=true,}"#),
        "{data}"
    );
}

fn candidate(dir: &Path, folder: &str, id: &str, side: &str, priority: i32) -> LoadedFaction {
    let root = dir.join(folder);
    write(
        &root,
        "faction.toml",
        &format!("schema = 1\nid = \"{id}\"\nname = \"{id}\"\nreplaces = \"{side}\"\n"),
    );
    load_mod_faction(&folder.to_lowercase(), priority, &root)
        .into_iter()
        .next()
        .expect("faction loads")
}

/// Phase E D82: a picked faction wins its side whatever the priorities are.
#[test]
fn a_picked_faction_beats_the_priority() {
    let dir = TempDir::new().unwrap();
    let all = || {
        vec![
            candidate(dir.path(), "Red", "red_army", "allied", 10),
            candidate(dir.path(), "Polish", "polish_army", "allied", 90),
            candidate(dir.path(), "Volks", "volkssturm", "axis", 50),
        ]
    };
    let ids = |p: &FactionPick| -> Vec<String> {
        let mut v: Vec<String> = p.active.iter().map(|lf| lf.faction.id.clone()).collect();
        v.sort();
        v
    };

    // No pick: the highest priority wins, as before.
    let p = pick_active_for(all(), None);
    assert_eq!(ids(&p), ["polish_army", "volkssturm"]);
    assert!(p.notes.is_empty());
    assert_eq!(p.skipped.len(), 1);
    let (quiet, skipped) = pick_active_quiet(all());
    assert_eq!(quiet.len(), 2);
    assert_eq!(skipped, p.skipped);

    // The pick wins against a higher priority; the other side is untouched.
    let plan = plan_of(r#", "factions": {"allied": "red_army"}"#);
    let p = pick_active_for(all(), Some(&plan));
    assert_eq!(ids(&p), ["red_army", "volkssturm"]);
    assert!(p.notes.is_empty());
    assert_eq!(p.skipped.len(), 1);
    assert!(
        p.skipped[0].contains("'polish' also replaces the Allies; 'red' is picked"),
        "{:?}",
        p.skipped
    );

    // A pick that names no loaded faction of that side: the priority decides, with a note.
    let plan = plan_of(r#", "factions": {"allied": "gone", "axis": "red_army"}"#);
    let p = pick_active_for(all(), Some(&plan));
    assert_eq!(ids(&p), ["polish_army", "volkssturm"]);
    assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
    assert!(
        p.notes[0].contains("picked for the Allies ('gone')"),
        "{:?}",
        p.notes
    );
    // A pick for a side no faction replaces says nothing.
    let plan = plan_of(r#", "factions": {"axis": "gone"}"#);
    let only_allied = vec![candidate(dir.path(), "Red", "red_army", "allied", 10)];
    let p = pick_active_for(only_allied, Some(&plan));
    assert!(p.notes.is_empty() && p.skipped.is_empty());
    assert_eq!(ids(&p), ["red_army"]);
}

#[test]
fn runtime_cleans_up_a_save_after_the_faction_is_removed() {
    run_harness("cleanup");
}

/// Every faction patch lands exactly once in the real game files, and the patched `main.lua`
/// still compiles.
#[test]
fn patches_match_the_vanilla_sources_once() {
    let base = qm_schema::dev_decompile!();
    if !base.join("main.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    write(
        &root,
        "faction.toml",
        &format!("{RED_ARMY}\n[standard_issue]\nkeep = [\"springfield\"]\n"),
    );
    let patches = build_faction_patches(&[loaded(&root)], None);
    assert!(patches
        .iter()
        .any(|p| p.id() == Some("qm_factions_keeps_springfield")));
    let mut patched_main = None;
    for patch in patches {
        let (target, entry, text) = match &patch {
            Patch::Pattern(p) => {
                let target = p.target.primary().to_string();
                let src = fs::read_to_string(base.join(&target)).unwrap();
                let mut rope = crop::Rope::from(src.as_str());
                let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
                (target, entry, rope.to_string())
            }
            Patch::Regex(p) => {
                let target = p.target.primary().to_string();
                let src = fs::read_to_string(base.join(&target)).unwrap();
                let mut rope = crop::Rope::from(src.as_str());
                let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
                (target, entry, rope.to_string())
            }
            _ => unreachable!(),
        };
        assert_eq!(
            entry.matched_count,
            1,
            "{:?} on {target}: {:?}",
            patch.id(),
            entry.warnings
        );
        if target == "main.lua" {
            // Apply both main.lua patches to the same text for the compile check.
            let current: String = patched_main
                .take()
                .unwrap_or_else(|| fs::read_to_string(base.join("main.lua")).unwrap());
            let mut rope = crop::Rope::from(current.as_str());
            if let Patch::Pattern(p) = &patch {
                p.apply("main.lua", &mut rope, Path::new("test"));
            }
            patched_main = Some(rope.to_string());
        } else if patch.id() == Some("qm_factions_vehicle_label") {
            assert!(text.contains("__qm_vehicle_label(player.deployedVehicles[id])"));
        } else if patch.id() == Some("qm_factions_keeps_springfield") {
            assert!(text.contains("__qm_keeps_springfield(player.deployedTroops[i]))) then"));
        } else if patch.id() == Some("qm_factions_magazines") {
            // The patched addParticle drops a faction's magazine and still drops the game's.
            let Some(lua) = lua_exe() else { continue };
            let file = dir.path().join("particlesSystem_patched.lua");
            fs::write(&file, &text).unwrap();
            let script = format!(
                r#"local img = {{ getWidth = function() return 40 end, getHeight = function() return 20 end }}
genericMag, ppshMag, ownMag = img, img, img
randNbr = function(n) return 1 end
player = {{ option_maxParticles = 1 }}
-- The modules the file requires as it loads; addParticle uses none of them.
for _, m in ipairs({{ 'particleLifecycle', 'cannonCasings', 'campaignMemorial' }}) do
  package.preload['includes/' .. m] = function() return {{}} end
end
assert((loadstring or load)(io.open([[{}]], 'rb'):read('*a'), '@particlesSystem.lua'))()
local function drop(typez) local p = {{}} addParticle(p, typez, 1, 2, 0) return p end
assert(drop('ppshMag').sprite == 'ppshMag')
assert(drop('ownMag').lifeSpan == nil, 'an unknown magazine is left empty by the game')
__qm_mag_sprites = {{ ownMag = true, goneMag = true }}
local p = drop('ownMag')
assert(p.sprite == 'ownMag' and p.typez == 'ownMag' and p.lifeSpan and p.velocity)
assert(p.xoffset == 20 and p.yoffset == 10)
p = drop('goneMag')
assert(p.sprite == 'genericMag' and p.lifeSpan, 'a missing image falls back to the generic magazine')
assert(drop('ppshMag').sprite == 'ppshMag')
print('MAGAZINES OK')"#,
                file.display()
            );
            let out = Command::new(lua).arg("-e").arg(script).output().unwrap();
            let seen = String::from_utf8_lossy(&out.stdout).to_string()
                + &String::from_utf8_lossy(&out.stderr);
            assert!(seen.contains("MAGAZINES OK"), "{seen}");
        } else {
            // The tag-sound check goes in front of vanilla's Garand check, same indent.
            assert!(text.contains("__qm_sound_by_tag[player.deployedTroops[idz].weapon.tag]) then"));
            assert!(text.contains("elseif(player.deployedTroops[idz].weapon.tag == \"m1\""));
            let compile = std::process::Command::new(lua_exe().unwrap_or_else(|| "lua".into()))
                .arg("-e")
                .arg(format!(
                    "assert((loadstring or load)(io.open([[{}]], 'rb'):read('*a')))",
                    {
                        let p = dir.path().join(target.replace('/', "_"));
                        fs::write(&p, &text).unwrap();
                        p.display().to_string()
                    }
                ))
                .output();
            if let Ok(out) = compile {
                assert!(
                    out.status.success(),
                    "{target} no longer compiles: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }
    let Some(lua) = lua_exe() else { return };
    let main = patched_main.unwrap();
    let out_path = dir.path().join("main_patched.lua");
    fs::write(&out_path, &main).unwrap();
    let script = format!(
        "local f = assert(io.open([[{}]], 'rb')); local src = f:read('*a'); f:close(); assert((loadstring or load)(src, '@main.lua')); print('COMPILES')",
        out_path.display()
    );
    let out = Command::new(lua).arg("-e").arg(script).output().unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("COMPILES"), "{text}");
}

/// The Sarge's title: the five patches land where the game names him, finds him and speaks of
/// him, and the patched files still compile.
#[test]
fn sarge_title_patches_match_the_vanilla_sources() {
    let base = qm_schema::dev_decompile!();
    if !base.join("includes/urb_engine.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    write(
        &root,
        "faction.toml",
        &RED_ARMY.replace(
            "cadet = \"Kursant\"\n",
            "cadet = \"Kursant\"\nsarge = \"Starshina\"\n",
        ),
    );
    let lf = loaded(&root);
    assert_eq!(
        lf.faction.ranks.as_ref().and_then(|r| r.sarge.as_deref()),
        Some("Starshina")
    );
    let mut files: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut seen = Vec::new();
    for patch in build_faction_patches(&[lf], None) {
        let Some(id) = patch
            .id()
            .filter(|id| id.starts_with("qm_factions_sarge"))
            .map(str::to_string)
        else {
            continue;
        };
        let Patch::Regex(p) = &patch else {
            panic!("{id} is a regex patch")
        };
        let target = p.target.primary().to_string();
        let text = files
            .entry(target.clone())
            .or_insert_with(|| fs::read_to_string(base.join(&target)).unwrap());
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
        let want = match id.as_str() {
            "qm_factions_sarge_found" => 2,
            "qm_factions_sarge_lines" => 5,
            _ => 1,
        };
        assert_eq!(entry.matched_count, want, "{id}: {:?}", entry.warnings);
        *text = rope.to_string();
        seen.push(id);
    }
    assert_eq!(seen.len(), 5, "{seen:?}");
    let urb = &files["includes/urb_engine.lua"];
    assert!(urb
        .contains(r#"if((__qm_is_sarge and __qm_is_sarge(grunt) or grunt.name == "Sarge")) then"#));
    assert!(urb.contains(r#"anounceStuff((__qm_sarge_text and __qm_sarge_text("HEADS UP, SARGE IN THE AO!!") or "HEADS UP, SARGE IN THE AO!!"))"#));
    assert!(urb.contains(r#".name = (__qm_sarge_text and __qm_sarge_text("Sarge") or "Sarge")"#));
    assert!(urb
        .contains(r#"__qm_sarge_text("There is only one Sarge. \nAnd he died on your watch!!")"#));
    assert!(
        !urb.contains(r#"name == "Sarge" and"#),
        "both finds are patched"
    );
    if let Some(lua) = lua_exe() {
        for (target, text) in &files {
            let p = dir.path().join(target.replace('/', "_"));
            fs::write(&p, text).unwrap();
            let out = Command::new(&lua)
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
}

/// [intro], promotion_skill and the weapon traits: each patch lands where the Eastern Front
/// mod's own patches did, and the patched files still compile.
#[test]
fn intro_promotion_and_trait_patches_match_the_vanilla_sources() {
    let base = qm_schema::dev_decompile!();
    if !base.join("includes/urb_engine.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    let extra = r#"
[intro]
date = "October 24, 1943"
unit = "Razvedvzvod, 117th Guards Rifle Regiment"
lines = ["Red Army Mod loaded!"]

[[weapons]]
tag = "ptrd"
based_on = "boysRifle"
kind = "at_rifle"

[[weapons]]
tag = "mosinBramit"
based_on = "springfield"
suppressed = true
reveal_chance = 3

[weapon_kinds.at_rifle]
like = "boysRifle"
ammo = "magazine"
"#;
    let text = RED_ARMY
        .replace(
            "cadet = \"Kursant\"\n",
            "cadet = \"Kursant\"\npromotion_skill = [5, 5, 5]\n",
        )
        .replace("[hooks]", &format!("{extra}\n[hooks]"));
    write(&root, "faction.toml", &text);
    let lf = loaded(&root);
    let mut files: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut seen = Vec::new();
    for patch in build_faction_patches(&[lf], None) {
        let Some(id) = patch.id().map(str::to_string) else {
            continue;
        };
        let want = match id.as_str() {
            "qm_factions_promotion_skill" => 3,
            s if s.starts_with("qm_factions_intro") => 1,
            _ => continue,
        };
        let (target, entry) = match &patch {
            Patch::Regex(p) => {
                let target = p.target.primary().to_string();
                let text = files
                    .entry(target.clone())
                    .or_insert_with(|| fs::read_to_string(base.join(&target)).unwrap());
                let mut rope = crop::Rope::from(text.as_str());
                let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
                *text = rope.to_string();
                (target, entry)
            }
            Patch::Pattern(p) => {
                let target = p.target.primary().to_string();
                let text = files
                    .entry(target.clone())
                    .or_insert_with(|| fs::read_to_string(base.join(&target)).unwrap());
                let mut rope = crop::Rope::from(text.as_str());
                let entry = p.apply(&target, &mut rope, Path::new("test")).unwrap();
                *text = rope.to_string();
                (target, entry)
            }
            _ => unreachable!(),
        };
        assert_eq!(
            entry.matched_count, want,
            "{id} on {target}: {:?}",
            entry.warnings
        );
        seen.push(id);
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
    let urb = &files["includes/urb_engine.lua"];
    let landing = &files["includes/landingSequence.lua"];
    assert!(landing.contains("title(hugeFont,(__qm_intro_date or 'June 6, 1944'),640,267,a)"));
    assert!(landing.contains("(__qm_intro_unit or 'Company C, 116th Regiment, 29th Division')"));
    let intro = &files["includes/menuIntro.lua"];
    let logo = intro
        .find("g.draw(logo,640,360,0,scale,scale,360,302)")
        .unwrap();
    let lines = intro
        .find("for __qm_i, __qm_line in ipairs(__qm_intro_lines) do")
        .unwrap();
    let end = intro[logo..].find("\n  end").unwrap() + logo;
    assert!(
        logo < lines && lines < end,
        "under the logo, while it shows"
    );
    for n in [("1", "5"), ("2", "10"), ("3", "15")] {
        assert!(
            urb.contains(&format!(
                "skill + (__qm_promotion_skill and __qm_promotion_skill[{}] or {})",
                n.0, n.1
            )),
            "rank {}",
            n.0
        );
    }
    assert!(
        urb.contains("specID)].skill + 15\n") || urb.contains("specID)].skill + 15\r\n"),
        "the Sniper's class bonus is left alone"
    );
    let Some(lua) = lua_exe() else { return };
    for (target, text) in &files {
        let p = dir.path().join(target.replace('/', "_"));
        fs::write(&p, text).unwrap();
        let out = Command::new(&lua)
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

/// A faction's weapon behaviour brings the weapon hooks for the keys it sets, and no others.
#[test]
fn weapon_behaviour_brings_its_hooks() {
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    let quiet = r#"
[[weapons]]
tag = "mosinBramit"
based_on = "springfield"
suppressed = true

[hooks]"#;
    write(&root, "faction.toml", &RED_ARMY.replace("\n[hooks]", quiet));
    let ids = |lf: LoadedFaction| -> Vec<String> {
        crate::patch::weapons::build_weapon_patches(&[], &[lf])
            .iter()
            .filter_map(|p| p.id().map(str::to_string))
            .collect()
    };
    assert_eq!(
        ids(loaded(&root)),
        ["qm_weapons_suppressed", "qm_weapons_reveal_chance"]
    );
    write(&root, "faction.toml", RED_ARMY);
    assert!(ids(loaded(&root)).is_empty(), "no behaviour, no hooks");
    let kind = r#"
[[weapons]]
tag = "ptrd"
based_on = "boysRifle"
kind = "at_rifle"

[weapon_kinds.at_rifle]
like = "boysRifle"
ammo = "magazine"

[hooks]"#;
    write(&root, "faction.toml", &RED_ARMY.replace("\n[hooks]", kind));
    let got = ids(loaded(&root));
    assert!(
        got.iter().any(|i| i == "qm_weapons_ammo_fire_ai"),
        "{got:?}"
    );
    assert!(
        got.iter().any(|i| i == "qm_weapons_vehicle_burst"),
        "like copies every key: {got:?}"
    );
    assert!(
        !got.iter().any(|i| i.starts_with("qm_weapons_fires")),
        "{got:?}"
    );
    // A pick-up's own weapon with no behaviour of its own: its magazine has to reload.
    let pickup = r#"
[[weapons]]
tag = "ptrd"
based_on = "springfield"
replaces_pickup = "boysRifle"

[hooks]"#;
    write(&root, "faction.toml", &RED_ARMY.replace("\n[hooks]", pickup));
    assert_eq!(ids(loaded(&root)), ["qm_weapons_prone_ready"]);
}

/// A file with an `[axis]` half: two factions, one per side, sharing the id. Picking keeps the
/// shared part on one active half only, whichever halves win.
#[test]
fn both_halves_share_once() {
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    let half = "\n[axis]\nname = \"Wehrmacht\"\nspawn_swap = { k98 = \"pps43\" }\n";
    write(&root, "faction.toml", &format!("{RED_ARMY}{half}"));
    let halves = load_mod_faction("redarmy", 50, &root);
    assert_eq!(halves.len(), 2);
    assert_eq!(halves[1].faction.replaces, Side::Axis);
    assert_eq!(halves[1].faction.id, "red_army");
    assert!(
        !halves[1].faction.weapons.is_empty(),
        "each half has a copy until picked"
    );

    // Both halves win: the Allied one keeps what they share.
    let active = pick_active_for(halves.clone(), None).active;
    assert_eq!(active.len(), 2);
    let allied = active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Allied)
        .unwrap();
    let axis = active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Axis)
        .unwrap();
    assert!(!allied.faction.weapons.is_empty() && allied.faction.hooks.is_some());
    assert!(
        axis.faction.weapons.is_empty()
            && axis.faction.hooks.is_none()
            && axis.faction.text.is_empty()
    );
    assert_eq!(
        axis.faction.spawn_swap.get("k98").map(String::as_str),
        Some("pps43"),
        "its own part stays"
    );
    let data = faction_data_lua(&active, None);
    assert_eq!(data.matches("hooks.lua").count(), 1, "hooks load once");
    let patches = build_faction_patches(&active, None);
    let Patch::Pattern(expected) = &patches[0] else {
        panic!()
    };
    assert!(expected.payload.contains(r#"["allied"]="red_army""#));
    assert!(expected.payload.contains(r#"["axis"]="red_army""#));

    // Another mod's Allies win: this mod's Germans carry the shared part themselves.
    let other_root = dir.path().join("Usa");
    write(
        &other_root,
        "faction.toml",
        "schema = 1\nid = \"us_army\"\nname = \"US Army\"\nreplaces = \"allied\"\n",
    );
    let mut candidates = load_mod_faction("usa", 60, &other_root);
    candidates.extend(halves);
    let active = pick_active_for(candidates, None).active;
    assert_eq!(active.len(), 2);
    let axis = active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Axis)
        .unwrap();
    assert_eq!(axis.mod_id, "redarmy");
    assert!(!axis.faction.weapons.is_empty() && axis.faction.hooks.is_some());
    let allied = active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Allied)
        .unwrap();
    assert_eq!(allied.mod_id, "usa");
}

#[test]
fn qm_toml_waves_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["wave_tables","campaign_where"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[[waves]]
wave = [10, 30]
units = [{ unit = "ss", count = [2, 4] }, { unit = "fj", count = 2, class = "gunner" }]

[[waves]]
where = { sectors = ["hurtgen_forest"] }
mode = "replace"
vehicles = [{ tag = "tiger" }]
"#,
    );
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    assert!(errs.is_empty(), "{errs:?}");
    let data = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("data patch");
    for want in [
        r#"["waves"]="#,
        r#"["unit"]="ss""#,
        r#"["class"]="gunner""#,
        r#"["mode"]="replace""#,
        r#"["tag"]="tiger""#,
        r#""hurtgen_forest""#,
    ] {
        assert!(data.contains(want), "{want}: {data}");
    }
}

#[test]
fn an_axis_factions_waves_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Insurgents");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "insurgents"
name = "Insurgents"
replaces = "axis"

[[waves]]
wave = 5
units = [{ unit = "volks", count = [3, 6], weapon = "mp40" }]

[[waves]]
where = { sectors = [11] }
mode = "replace"
units = [{ unit = "jager", count = 12 }]
"#,
    );
    let lf = load_mod_faction("insurgents", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    assert_eq!(lf.faction.waves.len(), 2);
    assert_eq!(lf.faction.waves[0].units[0].count, [3, 6]);
    assert_eq!(lf.faction.waves[0].wave, Some([5, 5]));
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    for want in [
        r#"["waves"]="#,
        r#"["unit"]="jager""#,
        r#"["weapon"]="mp40""#,
    ] {
        assert!(main.contains(want), "{want}");
    }
    assert!(main.contains("function R.load_waves(f)"));
    assert!(crate::patch::waves::wanted(&[], &[lf]));
}

/// A file with both sides: its `[[waves]]` stay on the Axis half when both halves run, which is
/// the one the runtime gives them to.
#[test]
fn a_two_sided_factions_waves_stay_on_its_axis_half() {
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    let waves = "\n[[waves]]\nwave = 3\nunits = [{ unit = \"ss\", count = 2 }]\n";
    let half = "\n[axis]\nname = \"Wehrmacht\"\n";
    write(&root, "faction.toml", &format!("{RED_ARMY}{waves}{half}"));
    let active = pick_active_for(load_mod_faction("redarmy", 50, &root), None).active;
    let axis = active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Axis)
        .expect("the Axis half");
    assert_eq!(axis.faction.waves.len(), 1);
    assert_eq!(axis.faction.waves[0].units[0].unit, "ss");
}

/// A faction's guided round reaches the game with its numbers, and brings the steering hook
/// and, for a top-attack round, the glancing-blow hook.
#[test]
fn a_factions_guided_round_reaches_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Guided");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "guided"
name = "Guided"
replaces = "allied"

[[ordnance]]
id = "atgm"
kind = "rifle"
sprite = "atgm.png"
guided = { turn_rate = 90, top_attack = true }
"#,
    );
    write(&root, "atgm.png", "");
    let lf = load_mod_faction("guided", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let g = lf.faction.ordnance[0].guided.clone().expect("guided");
    assert_eq!((g.turn_rate, g.seek, g.top_attack), (90.0, 250.0, true));
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(main.contains(r#"["guided"]="#) && main.contains(r#"["top_attack"]=true"#));
    assert_eq!(
        crate::patch::ordnance::build_guided_patches(&[], true).len(),
        1
    );
    let vehicle = crate::patch::vehicles::build_vehicle_patches(&[], std::slice::from_ref(&lf));
    assert!(
        vehicle.iter().any(
            |p| matches!(p, Patch::Regex(r) if r.id.as_deref() == Some("qm_vehicles_deflect"))
        ),
        "a top-attack round brings the glancing-blow hook"
    );
}

/// qm.toml's guided round reaches the data patch, and a mod that lists `guided_ordnance` gets the
/// steering hook and the glancing-blow hook.
#[test]
fn qm_toml_guided_ordnance_reaches_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["ordnance_tables","guided_ordnance"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[[ordnance]]
id = "javelin"
kind = "rifle"
sprite = "javelin.png"
guided = { seek = 400, top_attack = true }
"#,
    );
    put(&m, &["javelin.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["seek"]=400"#) && payload.contains(r#"["top_attack"]=true"#),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    for want in ["qm_ordnance_guided", "qm_vehicles_deflect"] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }
}

/// A faction's drones reach the data patch (a dropper's grenade by its full id), and a drone
/// brings the steering hook's plan flag and the glancing-blow hook (it dives on top).
#[test]
fn a_factions_drones_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Drones");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "drones"
name = "Drones"
replaces = "allied"

[[ordnance]]
id = "vog"
sprite = "vog.png"
impact = true

[[ordnance]]
id = "lancet"
kind = "loiter"
sprite = "lancet.png"
loiter = 12
radius = 120
health = 2
guided = { targets = "both" }

[[ordnance]]
id = "mavic"
kind = "loiter"
sprite = "mavic.png"
drops = { id = "vog", count = 3, every = 2 }
"#,
    );
    for f in ["vog.png", "lancet.png", "mavic.png"] {
        write(&root, f, "");
    }
    let lf = load_mod_faction("drones", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let lancet = &lf.faction.ordnance[1];
    let d = lancet.drone.clone().expect("drone keys");
    assert_eq!(
        (d.loiter, d.radius, d.health),
        (Some(12.0), Some(120.0), Some(2))
    );
    let mavic = lf.faction.ordnance[2].drone.clone().expect("drone keys");
    assert_eq!(mavic.drops.expect("drops").id, "drones:vog");
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(
        main.contains(r#"["kind"]="loiter""#)
            && main.contains(r#"["loiter"]=12"#)
            && main.contains(r#"["id"]="drones:vog""#),
        "{main}"
    );
    let vehicle = crate::patch::vehicles::build_vehicle_patches(&[], std::slice::from_ref(&lf));
    assert!(
        vehicle.iter().any(
            |p| matches!(p, Patch::Regex(r) if r.id.as_deref() == Some("qm_vehicles_deflect"))
        ),
        "a drone brings the glancing-blow hook"
    );
}

/// qm.toml's drones reach the data patch, and a mod that lists `loiter_ordnance` gets the
/// steering hook (drones fly on it) and the glancing-blow hook.
#[test]
fn qm_toml_drones_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["ordnance_tables","loiter_ordnance"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[[ordnance]]
id = "fpv"
kind = "loiter"
sprite = "fpv.png"
shot_chance = 5
"#,
    );
    put(&m, &["fpv.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["kind"]="loiter""#) && payload.contains(r#"["shot_chance"]=5"#),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    for want in ["qm_ordnance_guided", "qm_vehicles_deflect"] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }
}

/// A faction's overlays (a vehicle's and a variant's) reach the game with their files, and
/// bring the drawing and shot hooks.
#[test]
fn a_factions_vehicle_overlays_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Armour");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "armour"
name = "Armour"
replaces = "allied"

[[vehicles]]
reskin = "sherman"
overlays = [
  { file = "rws.png", follows = "target", offset = [-28, -40], range = 500 },
  { file = "dust.png", when = "moving", size = [90, 40], layer = "top" },
]

[[vehicle_variants]]
of = "sherman"
id = "bare"
overlays = []
"#,
    );
    for f in ["rws.png", "dust.png"] {
        write(&root, f, "");
    }
    let lf = load_mod_faction("armour", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let o = lf.faction.vehicles[0].overlays.clone().expect("overlays");
    assert_eq!(o.len(), 2);
    assert_eq!(o[0].follows.as_deref(), Some("target"));
    assert_eq!(lf.faction.vehicle_variants[0].overlays, Some(Vec::new()));
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(
        main.contains(r#"["file"]="rws.png""#) && main.contains(r#"["follows"]="target""#),
        "{main}"
    );
    let ids: Vec<String> =
        crate::patch::vehicles::build_vehicle_patches(&[], std::slice::from_ref(&lf))
            .iter()
            .filter_map(|p| p.id().map(str::to_string))
            .collect();
    for want in [
        "qm_vehicles_overlays_body",
        "qm_vehicles_overlays_turret",
        "qm_vehicles_overlays_top",
        "qm_vehicles_fired_explo",
        "qm_vehicles_fired_tracer",
    ] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }
}

/// qm.toml's overlays reach the data patch with their files as full paths (one whose file
/// isn't there left out), and a mod that lists `vehicle_overlays` gets the hooks.
#[test]
fn qm_toml_vehicle_overlays_reach_the_game_as_paths() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["vehicles","vehicle_overlays"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[vehicles.sherman]
overlays = [
  { file = "vehicles/hatch.png", follows = "turret", offset = [-14, -16] },
  { file = "vehicles/missing.png" },
]
"#,
    );
    put(&m, &["vehicles/hatch.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["image_file"]=""#)
            && payload.contains("ExampleMod/vehicles/hatch.png")
            && payload.contains(r#"["follows"]="turret""#),
        "{payload}"
    );
    assert!(
        !payload.contains("missing.png") && !payload.contains(r#"["file"]="#),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    for want in ["qm_vehicles_overlays_body", "qm_vehicles_fired_explo"] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }
}

/// A faction's turrets reach the game parents first with their files, and bring the drawing
/// hooks; qm.toml's reach the data patch with full paths (one whose file isn't there kept,
/// without a picture) for a mod that lists `vehicle_turrets`.
#[test]
fn vehicle_turrets_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Armour");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "armour"
name = "Armour"
replaces = "allied"

[[vehicles]]
reskin = "sherman"
turrets = [
  { id = "cmdr_mg", parent = "cmdr", file = "mg.png", gun = { damage = 150 } },
  { id = "cmdr", parent = "turret", file = "cupola.png", aims = "target" },
]
"#,
    );
    for f in ["mg.png", "cupola.png"] {
        write(&root, f, "");
    }
    let lf = load_mod_faction("armour", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let t = lf.faction.vehicles[0].turrets.clone().expect("turrets");
    assert_eq!(t[0].id, "cmdr");
    assert_eq!(t[1].parent.as_deref(), Some("cmdr"));
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(
        main.contains(r#"["file"]="cupola.png""#) && main.contains(r#"["parent"]="cmdr""#),
        "{main}"
    );
    let ids: Vec<String> =
        crate::patch::vehicles::build_vehicle_patches(&[], std::slice::from_ref(&lf))
            .iter()
            .filter_map(|p| p.id().map(str::to_string))
            .collect();
    for want in [
        "qm_vehicles_overlays_body",
        "qm_vehicles_overlays_turret",
        "qm_vehicles_overlays_top",
    ] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }

    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["vehicles","vehicle_turrets"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[vehicles.sherman]
turrets = [
  { id = "cmdr", parent = "turret", file = "vehicles/cupola.png", aims = "target" },
  { id = "cmdr_mg", parent = "cmdr", file = "vehicles/missing.png" },
]
"#,
    );
    put(&m, &["vehicles/cupola.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains("ExampleMod/vehicles/cupola.png")
            && payload.contains(r#"["id"]="cmdr_mg""#),
        "{payload}"
    );
    assert!(
        !payload.contains("missing.png") && !payload.contains(r#"["file"]="#),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    assert!(
        ids.iter().any(|i| i == "qm_vehicles_overlays_body"),
        "{ids:?}"
    );
}

/// A faction vehicle's fires: its own [[ordnance]] under the faction's id, a mod's id as
/// written, a muzzle with it; a mortar refused; and the shot hooks added.
#[test]
fn a_factions_vehicle_fires_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Guns");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "guns"
name = "Guns"
replaces = "allied"

[[ordnance]]
id = "javelin"
sprite = "javelin.png"
guided = { turn_rate = 120, top_attack = true }

[[vehicles]]
reskin = "m5"
fires = "javelin"
muzzle = [0, 30]

[[vehicle_variants]]
of = "sherman"
id = "tow"
fires = "other_mod:tow"
"#,
    );
    write(&root, "javelin.png", "");
    let lf = load_mod_faction("guns", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let v = &lf.faction.vehicles[0];
    assert_eq!(v.fires.as_deref(), Some("guns:javelin"));
    assert_eq!(v.muzzle, Some([0.0, 30.0]));
    assert_eq!(
        lf.faction.vehicle_variants[0].fires.as_deref(),
        Some("other_mod:tow")
    );
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(main.contains(r#"["fires"]="guns:javelin""#), "{main}");
    let ids: Vec<String> =
        crate::patch::vehicles::build_vehicle_patches(&[], std::slice::from_ref(&lf))
            .iter()
            .filter_map(|p| p.id().map(str::to_string))
            .collect();
    for want in [
        "qm_vehicles_fired_explo",
        "qm_vehicles_fired_tracer",
        "qm_vehicles_fired_queued",
        "qm_vehicles_fired_far",
    ] {
        assert!(ids.iter().any(|i| i == want), "{want}: {ids:?}");
    }

    // A mortar is not a gun's round.
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "guns"
name = "Guns"
replaces = "allied"

[[ordnance]]
id = "shell"
kind = "mortar"

[[vehicles]]
reskin = "m5"
fires = "shell"
"#,
    );
    let report = qm_schema::faction::load_faction(&root);
    assert!(report.faction.is_none());
    assert!(
        report.diagnostics.iter().any(|d| d
            .message
            .contains("vehicles[0] (m5).fires: [[ordnance]] shell is kind = \"mortar\"")),
        "{:?}",
        report.diagnostics
    );
}

/// A faction's aircraft reach the data patch with their files.
#[test]
fn a_factions_aircraft_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Air");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "air"
name = "Air"
replaces = "allied"

[[ordnance]]
id = "blackhawk"
kind = "lands"
sprite = "heli.png"
hover = 6
soldiers = [{ unit = "para", count = 4 }]
heal = { amount = "full", radius = 200 }
wreck = "wreck.png"
overlays = [{ file = "rotor.png", spin = 900 }]
"#,
    );
    for f in ["heli.png", "wreck.png", "rotor.png"] {
        write(&root, f, "");
    }
    let lf = load_mod_faction("air", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    let a = lf.faction.ordnance[0]
        .aircraft
        .clone()
        .expect("aircraft keys");
    assert_eq!((a.hover, a.soldiers.len()), (Some(6.0), 1));
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(
        main.contains(r#"["kind"]="lands""#)
            && main.contains(r#"["hover"]=6"#)
            && main.contains(r#"["unit"]="para""#)
            && main.contains("wreck.png")
            && main.contains("rotor.png"),
        "{main}"
    );
}

/// qm.toml's aircraft reach the data patch, and a mod that lists `aircraft_ordnance` gets the
/// drawing hook.
#[test]
fn qm_toml_aircraft_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["ordnance_tables","aircraft_ordnance"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[[ordnance]]
id = "chinook"
kind = "lands"
sprite = "chinook.png"
land = true
contents = ["loot_ration"]
cargo = 2
overlays = [{ file = "rotor.png", spin = 600 }]
"#,
    );
    put(&m, &["chinook.png", "rotor.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["kind"]="lands""#)
            && payload.contains(r#"["land"]=true"#)
            && payload.contains(r#"["cargo"]=2"#)
            && payload.contains("rotor.png"),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    assert!(ids.iter().any(|i| i == "qm_ordnance_aircraft"), "{ids:?}");
}

/// A faction's civilians reach the game with their frames' files.
#[test]
fn a_factions_civilians_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("Town");
    write(
        &root,
        "faction.toml",
        r#"schema = 1
id = "town"
name = "Town"
replaces = "axis"

[[civilians]]
count = 6
looks = [{ id = "man", folder = "civ/man" }]
hidden = { unit = "volks", chance = 10 }
"#,
    );
    for f in [
        "civ/man/idle.png",
        "civ/man/pinned.png",
        "civ/man/walk1.png",
    ] {
        write(&root, f, "");
    }
    let lf = load_mod_faction("town", 50, &root)
        .into_iter()
        .next()
        .expect("faction loads");
    assert_eq!(lf.faction.civilians.len(), 1);
    let patches = build_faction_patches(std::slice::from_ref(&lf), None);
    let main = patches
        .iter()
        .find_map(|p| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("qm_factions") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("the faction's patch");
    assert!(
        main.contains(r#"["civilians"]="#)
            && main.contains("civ/man/pinned.png")
            && !main.contains("walk1")
            && main.contains(r#"["unit"]="volks""#),
        "{main}"
    );
}

/// qm.toml's civilians reach the data patch with their files' full paths, and a mod that lists
/// `civilians` gets the drawing hook.
#[test]
fn qm_toml_civilians_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["civilians"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[[civilians]]
count = [3, 5]
spawn = "anywhere"
penalty = { xp = 10 }
looks = [{ id = "man", folder = "civ/man" }, { id = "boy", frames = { idle = "civ/boy.png" } }]
"#,
    );
    put(&m, &["civ/man/idle.png", "civ/man/dead.png", "civ/boy.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["civilians"]="#)
            && payload.contains(r#"["spawn"]="anywhere""#)
            && payload.contains(r#"["penalty_xp"]=10"#)
            && payload.contains("ExampleMod/civ/man/dead.png")
            && payload.contains("ExampleMod/civ/boy.png")
            && !payload.contains(r#"["folder"]"#),
        "{payload}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    assert!(ids.iter().any(|i| i == "qm_civilians_draw"), "{ids:?}");
}

/// qm.toml's map types reach the data patch with their files' full paths and a type with an
/// error left out, and a mod that lists `map_types` gets the map hooks.
#[test]
fn qm_toml_map_types_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["map_types"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[map_types.alleys]
length = 9000
sprites = { cobbleRoad = "art/asphalt.png" }
roads = [{ kind = "cobble", count = 2 }]
buildings = [{ object = "germanBuilding", count = 6, layout = "blocks" }]
rooftops = { chance = 50, image = "art/roof.png" }
objects = [{ object = "car", count = 4 }]

[map_types.alleys.groups.trees]
members = [{ id = "pine", image = "art/pine.png", as = "tree" }, { tree = 2 }]
count = 20
[map_types.alleys.groups.trees.children.bushes]
members = [{ image = "art/bush.png", as = "decal" }]

[map_types.alleys.groups.yards]
members = [{ prefab = [{ object = "hayBale" }, { image = "art/cart.png", dx = 60 }] }, { image = "art/pine.png", as = "tree", looks = [{ image = "art/snow_pine.png", snow = true }] }]

[map_types.broken]
buildings = [{ object = "castle" }]

[map]
types = [{ type = "alleys", weight = 2 }, { type = "game" }]
"#,
    );
    put(
        &m,
        &[
            "art/asphalt.png",
            "art/roof.png",
            "art/pine.png",
            "art/bush.png",
            "art/cart.png",
            "art/snow_pine.png",
        ],
    );
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["map_types"]="#)
            && payload.contains(r#"["alleys"]="#)
            && !payload.contains(r#"["broken"]="#)
            && payload.contains("ExampleMod/art/asphalt.png")
            && payload.contains("ExampleMod/art/roof.png")
            && payload.contains(r#"["image_key"]="example_mod:art/roof.png""#)
            && payload.contains("ExampleMod/art/pine.png")
            && payload.contains(r#"["image_key"]="example_mod:art/bush.png""#)
            && payload.contains(r#"["image_key"]="example_mod:art/cart.png""#)
            && payload.contains(r#"["image_key"]="example_mod:art/snow_pine.png""#)
            && payload.contains(r#"["types"]="#),
        "{payload}\n{errs:?}"
    );
    let ids: Vec<String> = loaded
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    assert!(ids.iter().any(|i| i.starts_with("qm_map_")), "{ids:?}");
}

/// qm.toml's resources reach the data patch, a resource with an error left out, and an
/// ability's cost and a buff's drain go with them.
#[test]
fn qm_toml_resources_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["resources"]}"#,
    );
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[resources.battery]
max = 60
regen = -0.5
classes = ["sniper"]

[resources.command]
scope = "commander"
max = 10

[resources.broken]
scope = "squad"

[buffs.nods]
night_sight = 1
drain = { battery = 1 }

[abilities.cas]
name = "CAS"
reveal = 20
cost = { command = 3 }
"#,
    );
    write(
        &m,
        "qm/more.toml",
        "[manifest]\nversion = \"1.0.0\"\n[buffs.lamp]\npin_resist = 1\ndrain = { battery = 2, other = 4 }\n",
    );
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_mod_data") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("data patch: {errs:?}"));
    assert!(
        payload.contains(r#"["resources"]="#)
            && payload.contains(r#"["battery"]="#)
            && payload.contains(r#"["command"]="#)
            && !payload.contains(r#"["broken"]="#)
            && payload.contains(r#"["drain"]="#)
            && payload.contains(r#"["cost"]="#),
        "{payload}"
    );
    // Its own resources by their full ids, wherever in the mod's files: another mod can have a
    // battery too.
    let all: String = loaded
        .iter()
        .filter_map(|(p, ..)| match p {
            Patch::Pattern(pp) => Some(pp.payload.as_str()),
            _ => None,
        })
        .filter(|t| t.contains("QM.Data.apply(\"example_mod\""))
        .collect();
    for want in [
        r#"["example_mod:battery"]=1"#,
        r#"["example_mod:command"]=3"#,
        r#"["example_mod:battery"]=2"#,
        r#"["other"]=4"#,
    ] {
        assert!(all.contains(want), "{want}: {all}");
    }
}

/// A mod of nothing but mod.json and structures.toml loads; its profiles reach the game as
/// data, a file key under the mod's id, and a profile with an error or a missing file is left
/// out on its own.
#[test]
fn structures_toml_reaches_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleStructures");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_structures","name":"Example","version":"1.0.0","qm_features":["structures"]}"#,
    );
    write(
        &m,
        "structures.toml",
        r#"
# The game's church.
[church]
floor_cover = { standing = 50, fortified = 75 }

[[church.zones]]
kind = "wall"
line = [[-283, -110], [417, -110]]
thickness = 10

[["art/hut.png".zones]]
cover = 40
box = [-20, -20, 20, 20]

[["art/missing.png".zones]]
kind = "wall"
box = [-5, -5, 5, 5]

[[sandBags.zones]]
kind = "wall"
cover = 140
box = [-5, -5, 5, 5]
"#,
    );
    put(&m, &["art/hut.png"]);
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload = loaded
        .iter()
        .find_map(|(p, ..)| match p {
            Patch::Pattern(pp) if pp.id.as_deref() == Some("example_structures_structures") => {
                Some(pp.payload.clone())
            }
            _ => None,
        })
        .expect("structures patch");
    assert!(payload.contains(r#"["church"]="#), "{payload}");
    assert!(
        payload.contains(r#"["example_structures:art/hut.png"]="#),
        "{payload}"
    );
    assert!(!payload.contains("missing.png"), "{payload}");
    assert!(!payload.contains("sandBags"), "{payload}");
    assert!(errs.is_empty(), "{errs:?}");
}

/// A faction with errors is not loaded, and its problems go into the notes the patch report
/// carries for the launcher, the refusal first.
#[test]
fn faction_load_problems_reach_the_notes() {
    let dir = tempfile::tempdir().unwrap();
    let root = red_army_mod(dir.path());
    std::fs::remove_file(root.join("weapons/pps43_mag.png")).unwrap();
    let mut notes = Vec::new();
    let loaded = crate::patch::faction::load_mod_faction_noted("redarmy", 50, &root, &mut notes);
    assert!(loaded.is_empty(), "a faction with errors is not loaded");
    assert!(
        notes[0].starts_with("redarmy: faction.toml was not loaded because of errors"),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("redarmy: faction.toml: ") && n.contains("pps43_mag.png")),
        "{notes:?}"
    );

    let root = red_army_mod(&dir.path().join("clean"));
    let mut notes = Vec::new();
    assert!(
        !crate::patch::faction::load_mod_faction_noted("redarmy", 50, &root, &mut notes).is_empty()
    );
    assert!(
        notes.iter().all(|n| !n.contains("was not loaded")),
        "{notes:?}"
    );
}

/// Two active factions of different mods with the same weapon: the Axis one's is kept. The
/// same mod's two halves, or a rule that is the same in both mods, are no collision.
#[test]
fn weapon_tags_and_sprite_rules_of_two_mods_collide() {
    use crate::patch::loader::name_collisions;
    use crate::patch::SpriteRule;
    let dir = tempfile::tempdir().unwrap();
    let allied = loaded(&red_army_mod(dir.path()));
    let tag = allied.faction.weapons[0].tag.clone();
    let mut axis = allied.clone();
    axis.mod_id = "other_mod".into();
    axis.faction.replaces = qm_schema::faction::Side::Axis;
    // Axis listed first: the order of the list does not decide.
    let found = name_collisions(&[], &[axis.clone(), allied.clone()]);
    let w = found
        .iter()
        .find(|c| c.kind == "weapon_tag" && c.name == tag)
        .expect("the weapon");
    assert_eq!(w.mods, vec!["redarmy".to_string(), "other_mod".to_string()]);
    assert_eq!(w.used.as_deref(), Some("other_mod"));
    let mut same_mod = axis.clone();
    same_mod.mod_id = "redarmy".into();
    assert!(name_collisions(&[], &[allied, same_mod])
        .iter()
        .all(|c| c.kind != "weapon_tag"));

    let rule = |w: f64| SpriteRule {
        size: Some([w, 10.0]),
        ..SpriteRule::default()
    };
    let rules = vec![
        ("example_mod".to_string(), "top_m1".to_string(), rule(20.0)),
        ("other_mod".to_string(), "top_m1".to_string(), rule(30.0)),
        ("example_mod".to_string(), "side_m1".to_string(), rule(20.0)),
        ("other_mod".to_string(), "side_m1".to_string(), rule(20.0)),
    ];
    let found = name_collisions(&rules, &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].kind.as_str(), found[0].name.as_str()),
        ("sprite_rule", "top_m1")
    );
    assert_eq!(found[0].used, None);
}

/// A half with its own id: the profile picks the side by it and the save remembers it, while
/// the shared entries keep the file's id; civilians are added by one side only.
#[test]
fn a_side_with_its_own_id_is_picked_and_saved_by_it() {
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    let half = "\n[axis]\nid = \"east_army\"\nname = \"East Army\"\n";
    write(&root, "faction.toml", &format!("{RED_ARMY}{half}"));
    let mut halves = load_mod_faction("redarmy", 50, &root);
    assert_eq!(halves.len(), 2);
    assert_eq!(
        (
            halves[1].faction.id.as_str(),
            halves[1].faction.side_id.as_str()
        ),
        ("red_army", "east_army")
    );
    // Civilians are the file's: on both copies until picked, then on the Allied one only.
    let people = vec![qm_schema::faction::civilians::ResolvedCivilians {
        count: [1, 1],
        chance: None,
        r#where: None,
        spawn: "edge".into(),
        looks: Vec::new(),
        speed: 1.0,
        health: 1.0,
        stray: 0.0,
        scale: 1.0,
        penalty_xp: None,
        hidden: None,
    }];
    halves[1].faction.civilians = people.clone();
    halves[0].faction.civilians = people;

    let plan = plan_of(r#", "factions": {"axis": "east_army"}"#);
    let p = pick_active_for(halves.clone(), Some(&plan));
    assert!(p.notes.is_empty(), "{:?}", p.notes);
    let axis = p
        .active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Axis)
        .unwrap();
    let allied = p
        .active
        .iter()
        .find(|lf| lf.faction.replaces == Side::Allied)
        .unwrap();
    assert!(axis.faction.civilians.is_empty() && allied.faction.civilians.len() == 1);
    // The file's id names no Axis side.
    let plan = plan_of(r#", "factions": {"axis": "red_army"}"#);
    assert_eq!(pick_active_for(halves.clone(), Some(&plan)).notes.len(), 1);

    let patches = build_faction_patches(&p.active, None);
    let text: String = patches.iter().map(|p| format!("{p:?}")).collect();
    assert!(
        text.contains(r#"[\"axis\"]=\"east_army\""#) || text.contains(r#"["axis"]="east_army""#),
        "the save check expects the side's id"
    );
}

/// Finding 4 of the 2026-12-12 test campaign: with only one side of a two-sided file running,
/// the other side's pools and (for the Allies) the ordnance's class skills stay out, so they
/// don't arm or bind another mod's faction; neutral and own-side edits stay.
#[test]
fn a_half_running_alone_leaves_out_the_other_sides_edits() {
    let dir = TempDir::new().unwrap();
    let root = red_army_mod(dir.path());
    put(&root, &["grenades/g.png"]);
    let extra = "\n[pools.axis]\nremove = [\"k98\"]\n\n[[ordnance]]\nid = \"g\"\nsprite = \"grenades/g.png\"\nexplosion = \"faust\"\nskill = { class = \"rifle\", slot = 2 }\n\n[sound_lines.voice]\nfiles = [\"voices/contact1.wav\"]\nreplaces = [\"contact\", \"axisHurt\", \"rainSound\"]\n";
    let half = "\n[axis]\nname = \"Wehrmacht\"\nspawn_swap = { k98 = \"pps43\" }\n";
    write(&root, "faction.toml", &format!("{RED_ARMY}{extra}{half}"));
    let halves = load_mod_faction("redarmy", 50, &root);
    assert_eq!(halves.len(), 2, "both halves load");
    let other = |id: &str, side: &str| {
        let r = dir.path().join(id);
        write(
            &r,
            "faction.toml",
            &format!("schema = 1\nid = \"{id}\"\nname = \"{id}\"\nreplaces = \"{side}\"\n"),
        );
        load_mod_faction(id, 60, &r)
    };
    let half_of = |p: &FactionPick, side: Side| {
        p.active
            .iter()
            .find(|lf| lf.faction.replaces == side)
            .unwrap()
            .clone()
    };
    let skill_of = |lf: &LoadedFaction| lf.faction.ordnance[0].skill_class.clone();

    // Both halves run: nothing is left out.
    let both = pick_active_for(halves.clone(), None);
    let allied = half_of(&both, Side::Allied);
    assert!(
        allied.faction.pools.contains_key("grunt") && allied.faction.pools.contains_key("axis")
    );
    assert_eq!(skill_of(&allied).as_deref(), Some("rifle"));
    assert!(both.trimmed.is_empty(), "{:?}", both.trimmed);

    // Another mod's Allies: the Germans run alone, without the Allied pool or the skill.
    let mut c = other("usa", "allied");
    c.extend(halves.clone());
    let p = pick_active_for(c, None);
    let axis = half_of(&p, Side::Axis);
    assert_eq!(axis.mod_id, "redarmy");
    assert!(!axis.faction.pools.contains_key("grunt"));
    assert!(
        axis.faction.pools.contains_key("axis"),
        "its own side's pool stays"
    );
    assert_eq!(skill_of(&axis), None);
    assert_eq!(axis.faction.ordnance.len(), 1, "the grenade itself stays");
    assert_eq!(
        axis.faction.sound_lines["voice"].replaces,
        ["axisHurt", "rainSound"],
        "the Allies' voices go; the Germans' and other sounds stay"
    );
    assert_eq!(
        p.trimmed,
        ["Faction mod 'redarmy': its side for the Allies is not picked, so its edits for the Allies are left out: [pools.allied], [pools.grunt], [sound_lines.hurt]'s voices of the Allies, [sound_lines.voice]'s voices of the Allies, red_army:g's class skill."]
    );

    // Another mod's Germans: the Allies run alone, without the Axis pool; the skill stays.
    let mut c = other("wehr", "axis");
    c.extend(halves);
    let p = pick_active_for(c, None);
    let allied = half_of(&p, Side::Allied);
    assert_eq!(allied.mod_id, "redarmy");
    assert!(!allied.faction.pools.contains_key("axis"));
    assert!(allied.faction.pools.contains_key("grunt"));
    assert_eq!(skill_of(&allied).as_deref(), Some("rifle"));
    assert_eq!(
        allied.faction.sound_lines["voice"].replaces,
        ["contact", "rainSound"]
    );
    assert_eq!(p.trimmed.len(), 1);
}

/// `[sound_lines]` in qm.toml and a sounds.toml reach QM.Data with each file's full path and
/// weight; a line whose file is missing is left out (its warning: qm-schema's sounds tests).
#[test]
fn sound_lines_reach_the_game() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["sound_lines"]}"#,
    );
    put(&m, &["vo/a.ogg", "vo/b.ogg", "vo/c.wav"]);
    write(
        &m,
        "qm.toml",
        r#"
[manifest]
version = "1.0.0"

[sound_lines.contact]
files = ["vo/a.ogg", { file = "vo/b.ogg", weight = 3 }]
replaces = ["contact", "manDown"]

[sound_lines.lost]
files = ["vo/none.ogg"]
replaces = ["bleeding"]
"#,
    );
    write(
        &m,
        "sounds.toml",
        "[sound_lines.quiet]\nfiles = []\nreplaces = [\"crateJoke\"]\n\n[sound_lines.rain]\nfiles = [\"vo/c.wav\"]\nreplaces = [\"rainSound\"]\n",
    );
    let (loaded, errs) = crate::patch::loader::load_patches_reporting(dir.path()).unwrap();
    let payload_of = |id: &str| {
        loaded
            .iter()
            .find_map(|(p, ..)| match p {
                Patch::Pattern(pp) if pp.id.as_deref() == Some(id) => Some(pp.payload.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{id}: {errs:?}"))
    };
    let data = payload_of("example_mod_data");
    let full = m.join("vo/b.ogg").to_string_lossy().replace('\\', "/");
    assert!(
        data.contains(r#"["sound_lines"]="#)
            && data.contains(r#"["contact"]="#)
            && data.contains(&full)
            && data.contains(r#"["weight"]=3"#)
            && data.contains(r#""manDown""#)
            && !data.contains(r#"["lost"]="#),
        "{data}"
    );
    let sounds = payload_of("example_mod_sounds");
    assert!(
        sounds.contains(r#"["quiet"]="#) && sounds.contains(r#"["rain"]="#),
        "{sounds}"
    );
    assert!(errs.is_empty(), "{errs:?}");
}

/// A mod that registers an impact explosion from Lua alone gets the hook that keeps the game's
/// blast out of it.
#[test]
fn era_weapons_alone_gets_the_impact_hook() {
    let dir = TempDir::new().unwrap();
    let m = dir.path().join("ExampleMod");
    write(
        &m,
        "mod.json",
        r#"{"id":"example_mod","name":"Example","version":"1.0.0","qm_features":["era_weapons"]}"#,
    );
    write(
        &m,
        "main.lua",
        "QM.Explosions.register({ id = \"arrow\", impact = true })\n",
    );
    write(&m, "qm.toml", "[manifest]\nversion = \"1.0.0\"\n");
    let ids: Vec<String> = load_patches_new(dir.path())
        .unwrap()
        .iter()
        .filter_map(|(p, ..)| p.id().map(str::to_string))
        .collect();
    assert!(ids.iter().any(|i| i == "qm_explosions_impact"), "{ids:?}");
}
