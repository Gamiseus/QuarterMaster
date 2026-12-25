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

[[weapons]]
reskin = "g43"
sound = "no_such_sound"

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
