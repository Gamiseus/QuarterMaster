use super::*;
use std::path::PathBuf;
use tempfile::TempDir;

/// A mod folder with the given files (contents don't matter for checking).
fn mod_with(files: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for f in files {
        let p = dir.path().join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
    }
    dir
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p: PathBuf = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn errors(r: &FactionReport) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message.clone())
        .collect()
}

fn warnings(r: &FactionReport) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Warning)
        .map(|d| d.message.clone())
        .collect()
}

const HEADER: &str = "schema = 1\nid = \"red_army\"\nname = \"Red Army\"\nreplaces = \"allied\"\n";

#[test]
fn full_faction_resolves() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/base/aim.png",
        "units/base/reload1.png",
        "units/base/notes.png",
        "units/sarge/idle.png",
        "units/sarge/smoking1.png",
        "weapons/mosin_top.png",
        "weapons/mosin_side.png",
        "weapons/mosin1.wav",
        "weapons/mosin2.wav",
        "weapons/mosin10.wav",
        "weapons/pps43_top.png",
        "weapons/pps43_side.png",
        "weapons/pps43.ogg",
        "voices/contact1.wav",
        "voices/contact2.wav",
        "voices/hurt1.wav",
        "voices/advance.wav",
        "voices_fr/frenchKill1.wav",
        "vehicles/t34/body.png",
        "vehicles/t34/turret.png",
        "vehicles/t34/debris1.png",
        "vehicles/t34/debris2.png",
        "vehicles/t34/second.png",
        "icons/rifle.png",
        "flag.png",
        "horn.wav",
        "hooks.lua",
    ]);
    write(
        dir.path(),
        "names/last.txt",
        "\u{feff}Ivanov\n# comment\n\nPetrov\r\n",
    );
    let toml = format!(
        r#"{HEADER}side_name = "Soviet"

[units.base]
folder = "units/base"

[units.sarge]
folder = "units/sarge"
copy_from = "base"

[[weapons]]
reskin = "m1"
name = "Mosin"
description = "Bolt rifle."
top_sprite = "weapons/mosin_top.png"
side_sprite = "weapons/mosin_side.png"
sound = "weapons/mosin"
stats = {{ action = "bolt", ammo = 5, maxAmmo = 5 }}

[[weapons]]
tag = "pps43"
based_on = "m3"
name = "PPS-43"
top_sprite = "weapons/pps43_top.png"
side_sprite = "weapons/pps43_side.png"
sound = "weapons/pps43"
loot_side = "allied"
pools = ["smg"]

[spawn_swap]
tommy = "ppsh41"

[pools.grunt]
add = ["pps43"]
remove = ["springfield"]

[classes.rifle]
name = "Rifleman"
description = "Strelok."
start_weapon = "m1"
unlocks = ["svt40", "ppsh41", "pps43"]
icon = "icons/rifle.png"

[classes.gunner]
name = "Machine Gunner"
bonus = {{ speed = -10, detect_range = 1.2 }}

[classes.commando]
description = "Razvedchik."
skills = ["a", "b", "c"]

[names]
last_file = "names/last.txt"
vehicles = ["Za Rodinu"]

[voices]
folder = "voices"
map = {{ hurt = "alliedHurt", advance = "advanceOrder" }}
dirs = {{ frenchies = "voices_fr" }}

[text]
mouseOverLightSpec = "Scout"

[sprites]
parachuteAllied = "flag.png"

[sounds]
airRaid = "horn.wav"

[[vehicles]]
reskin = "sherman"
name = "T-34/76"
body = "vehicles/t34/body.png"
turret = "vehicles/t34/turret.png"
debris = "vehicles/t34/debris"
parts = {{ SecondTurret1 = "vehicles/t34/second.png" }}

[hooks]
lua = "hooks.lua"
"#
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().expect("resolves");

    // Frames are keyed by vanilla unit tag; stray files are reported, copy_from fills gaps.
    let base = &f.frames["allied"];
    assert_eq!(base["idle"], "units/base/idle.png");
    assert_eq!(base["reload1"], "units/base/reload1.png");
    assert!(!base.contains_key("notes"));
    assert!(warnings(&r).iter().any(|w| w.contains("notes.png")));
    let sarge = &f.frames["sarge"];
    assert_eq!(sarge["idle"], "units/sarge/idle.png");
    assert_eq!(sarge["aim"], "units/base/aim.png");
    assert_eq!(sarge["smoking1"], "units/sarge/smoking1.png");

    // Weapons: numbered sound pool in number order, single file pool, text folded in.
    let mosin = &f.weapons[0];
    assert_eq!(mosin.mode, "reskin");
    assert_eq!(
        mosin.sounds,
        vec![
            "weapons/mosin1.wav",
            "weapons/mosin2.wav",
            "weapons/mosin10.wav"
        ]
    );
    assert_eq!(f.weapons[1].sounds, vec!["weapons/pps43.ogg"]);
    assert_eq!(f.text["weaponText_m1"], "Bolt rifle.");
    assert_eq!(f.text["weaponText_pps43"], "PPS-43");

    // Pools: loot_side and pools merge with [pools].
    assert_eq!(f.pools["allied"].add, vec!["pps43"]);
    assert_eq!(f.pools["smg"].add, vec!["pps43"]);
    assert_eq!(f.pools["grunt"].remove, vec!["springfield"]);

    // Classes: full text, name-only and description-only markers, skills, commando alias.
    assert_eq!(f.text["mouseOverRifleSpec"], "Rifleman, Strelok.");
    assert_eq!(f.text["mouseOverGunnerSpec::name"], "Machine Gunner");
    assert_eq!(f.text["mouseOverCommandoSpec::description"], "Razvedchik.");
    assert_eq!(f.text["mouseOverSOFSpec::description"], "Razvedchik.");
    assert_eq!(f.text["commando_skillText_2"], "b");
    assert_eq!(f.classes["rifle"].icon.as_deref(), Some("icons/rifle.png"));
    assert_eq!(f.text["mouseOverLightSpec"], "Scout");

    // Names: comments, blank lines, BOM and CRLF are dropped.
    let names = f.names.as_ref().unwrap();
    assert_eq!(
        names.soldiers.as_ref().unwrap().last,
        vec!["Ivanov", "Petrov"]
    );
    assert_eq!(names.vehicles, vec!["Za Rodinu"]);

    // Voices: renamed numbered pools and singles, extra folder.
    let main = f
        .voices
        .iter()
        .find(|v| v.vanilla_dir == "sounds/vo/allied")
        .unwrap();
    assert_eq!(main.exact["alliedHurt1"], "voices/hurt1.wav");
    assert_eq!(main.exact["advanceOrder"], "voices/advance.wav");
    assert_eq!(
        main.pools["contact"],
        vec!["voices/contact1.wav", "voices/contact2.wav"]
    );
    assert!(f
        .voices
        .iter()
        .any(|v| v.vanilla_dir == "sounds/vo/frenchies"));

    // Vehicles: named parts and free parts become game globals.
    let t34 = &f.vehicles[0];
    assert_eq!(t34.parts["shermanBody"], "vehicles/t34/body.png");
    assert_eq!(t34.parts["shermanSecondTurret1"], "vehicles/t34/second.png");
    assert_eq!(t34.debris.len(), 2);
    assert_eq!(f.hooks.as_deref(), Some("hooks.lua"));
    assert_eq!(f.sprites["parachuteAllied"], "flag.png");
}

#[test]
fn unknown_keys_and_bad_toml_are_errors() {
    let dir = mod_with(&[]);
    let r = check_faction(&format!("{HEADER}colour = \"red\"\n"), dir.path());
    assert!(r.faction.is_none());
    assert!(errors(&r)[0].contains("colour"), "{:?}", r.diagnostics);

    let r = check_faction("schema = 1\nid = ", dir.path());
    assert!(r.faction.is_none());
    assert_eq!(errors(&r).len(), 1);

    let r = check_faction(&HEADER.replace("schema = 1", "schema = 2"), dir.path());
    assert!(errors(&r)[0].contains("schema = 2"));

    let r = check_faction(&HEADER.replace("red_army", "Red Army"), dir.path());
    assert!(errors(&r)[0].contains("lowercase"));
}

#[test]
fn weapon_rules() {
    let dir = mod_with(&["a.png"]);
    let cases = [
        ("[[weapons]]\nreskin = \"m1\"\ntag = \"x\"\n", "not both"),
        ("[[weapons]]\nname = \"x\"\n", "needs reskin"),
        ("[[weapons]]\nreskin = \"m99\"\n", "not a vanilla weapon"),
        (
            "[[weapons]]\ntag = \"m1\"\nbased_on = \"m1\"\n",
            "already a vanilla weapon",
        ),
        ("[[weapons]]\ntag = \"new\"\n", "needs based_on"),
        (
            "[[weapons]]\ntag = \"new\"\nbased_on = \"nope\"\n",
            "based_on \"nope\"",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\nloot_side = \"allied\"\n",
            "only apply to new weapons",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\n[[weapons]]\nreskin = \"m1\"\n",
            "more than once",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\nstats = { action = \"pump\" }\n",
            "stats.action",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\nstats = { ammo = 0 }\n",
            "at least 1",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\nstats = { range = -5.0 }\n",
            "can't be negative",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\nsound = \"weapons/none\"\n",
            "no wav/ogg/mp3 files",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\ntop_sprite = \"../outside.png\"\n",
            "inside the mod folder",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\ntop_sprite = \"C:/x.png\"\n",
            "inside the mod folder",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\ntop_sprite = \"missing.png\"\n",
            "not found",
        ),
        (
            "[[weapons]]\nreskin = \"m1\"\ntop_sprite = \"a.txt\"\n",
            "must be one of",
        ),
        (
            "[[weapons]]\ntag = \"x\"\nbased_on = \"m3\"\npools = [\"bogus\"]\n",
            "not a weapon pool",
        ),
    ];
    for (body, expect) in cases {
        let r = check_faction(&format!("{HEADER}{body}"), dir.path());
        assert!(
            errors(&r).iter().any(|e| e.contains(expect)),
            "case {body:?}: expected {expect:?}, got {:?}",
            r.diagnostics
        );
        assert!(r.faction.is_none());
    }
}

#[test]
fn weapon_sound_can_name_a_game_sound() {
    let dir = mod_with(&["weapons/mosin1.wav"]);
    let r = check_faction(
        &format!(
            "{HEADER}[[weapons]]
reskin = \"m1\"
sound = \"springfieldSound\"
[[weapons]]
reskin = \"bar\"
sound = \"weapons/mosin\"
"
        ),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    assert_eq!(f.weapons[0].sound_name.as_deref(), Some("springfieldSound"));
    assert!(f.weapons[0].sounds.is_empty());
    assert_eq!(f.weapons[1].sound_name, None);
    assert_eq!(f.weapons[1].sounds, vec!["weapons/mosin1.wav"]);
}

#[test]
fn weapon_magazine_names() {
    let dir = mod_with(&["weapons/pan.png", "misc/drum.png"]);
    let r = check_faction(
        &format!(
            "{HEADER}[[weapons]]
reskin = \"m1\"
mag_sprite = \"ppshMag\"
[[weapons]]
reskin = \"bar\"
mag_sprite = \"weapons/pan.png\"
[[weapons]]
reskin = \"bren\"
mag_sprite = \"drumMag\"
[[weapons]]
reskin = \"sten\"
mag_sprite = \"noSuchMag\"
[sprites]
drumMag = \"misc/drum.png\"
"
        ),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let w = warnings(&r);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("noSuchMag") && w[0].contains("[sprites]"),
        "{w:?}"
    );
    let f = r.faction.unwrap();
    assert_eq!(f.weapons[0].mag_name.as_deref(), Some("ppshMag"));
    assert_eq!(f.weapons[1].mag_file.as_deref(), Some("weapons/pan.png"));
    assert_eq!(f.weapons[2].mag_name.as_deref(), Some("drumMag"));
    for m in vanilla::MAGAZINES {
        assert!(vanilla::is_magazine(m));
    }
}

#[test]
fn spawn_swap_and_pools() {
    let dir = mod_with(&[]);
    let r = check_faction(
        &format!("{HEADER}[spawn_swap]\nk98 = \"svt40\"\n"),
        dir.path(),
    );
    assert!(errors(&r).is_empty());
    assert!(warnings(&r).iter().any(|w| w.contains("14 place(s)")));

    let r = check_faction(
        &format!("{HEADER}[spawn_swap]\ntommy = \"made_up\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("made_up"));

    let r = check_faction(
        &format!("{HEADER}[pools.allied]\nremove = [\"made_up\"]\n"),
        dir.path(),
    );
    assert!(warnings(&r)[0].contains("nothing to remove"));

    let r = check_faction(
        &format!("{HEADER}[pools.navy]\nadd = [\"m1\"]\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("not a pool"));

    // Item pools, weights and only.
    let r = check_faction(
        &format!(
            "{HEADER}[pools.loot]\nremove = [\"loot_contactFrag\"]\nadd = [\"loot_mod_item\"]\nweights = {{ loot_medPack = 3, side_m1 = 1 }}\n\n[pools.grunt]\nonly = [\"m1\", \"made_up\"]\n\n[pools.supply]\nonly = []\n"
        ),
        dir.path(),
    );
    let e = errors(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("pools.grunt.only") && m.contains("made_up")),
        "{e:?}"
    );
    assert!(
        e.iter()
            .any(|m| m.contains("pools.supply.only") && m.contains("empty")),
        "{e:?}"
    );
    assert!(
        warnings(&r).iter().any(|m| m.contains("loot_mod_item")),
        "{:?}",
        warnings(&r)
    );
    let r = check_faction(
        &format!(
            "{HEADER}[pools.loot]\nremove = [\"loot_contactFrag\"]\nweights = {{ loot_medPack = 3, side_m1 = 1 }}\n\n[pools.grunt]\nonly = [\"m1\"]\n"
        ),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let loot = &f.pools["loot"];
    assert_eq!(loot.remove, vec!["loot_contactFrag"]);
    assert_eq!(loot.weights.get("loot_medPack"), Some(&3));
    assert_eq!(f.pools["grunt"].only, Some(vec!["m1".to_string()]));
    // A qm.toml's [pools]: a weapon another mod makes is a warning.
    let mut table = BTreeMap::new();
    table.insert(
        "allied".to_string(),
        PoolEdit {
            add: vec!["mod_gun".into()],
            ..PoolEdit::default()
        },
    );
    let (out, diags) = check_pools(&table);
    assert_eq!(out["allied"].add, vec!["mod_gun"]);
    assert!(
        diags
            .iter()
            .all(|d| d.severity != DiagnosticSeverity::Error),
        "{diags:?}"
    );
}

#[test]
fn class_rules() {
    let dir = mod_with(&[]);
    let r = check_faction(
        &format!("{HEADER}[classes.pilot]\nname = \"x\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("not a class slot"));
    let r = check_faction(
        &format!("{HEADER}[classes.rifle]\nunlocks = [\"m1\"]\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("exactly 3"));
    let r = check_faction(
        &format!("{HEADER}[classes.rifle]\nstart_weapon = \"laser\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("laser"));
    let r = check_faction(
        &format!("{HEADER}[classes.rifle]\nbonus = {{ detect_range = 0 }}\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("multiplier"));
    let axis = HEADER.replace("\"allied\"", "\"axis\"");
    let r = check_faction(
        &format!("{axis}[classes.rifle]\nname = \"x\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("only the Allied side"));
}

#[test]
fn unit_rules() {
    let dir = mod_with(&["u/idle.png"]);
    let r = check_faction(
        &format!("{HEADER}[units.volks]\nfolder = \"u\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("no \"volks\" unit"));
    let r = check_faction(
        &format!("{HEADER}[units.base]\nframes = {{ jagerMove = \"u/idle.png\" }}\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("jagerMove"));
    let r = check_faction(
        &format!("{HEADER}[units.base]\nfolder = \"u\"\ncopy_from = \"base\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("itself"));
    let r = check_faction(
        &format!("{HEADER}[units.para]\ncopy_from = \"sarge\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("no [units.sarge]"));
    let r = check_faction(
        &format!("{HEADER}[units.base]\nfolder = \"missing\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("folder \"missing\" not found"));

    // Axis side: base maps to the vanilla "axis" tag, officers to "officer".
    let axis = HEADER.replace("\"allied\"", "\"axis\"");
    let r = check_faction(
        &format!("{axis}[units.base]\nfolder = \"u\"\n[units.officer]\ncopy_from = \"base\"\n"),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    assert_eq!(f.frames["axis"]["idle"], "u/idle.png");
    assert_eq!(f.frames["officer"]["idle"], "u/idle.png");
}

#[test]
fn vehicle_names_and_voice_rules() {
    let dir = mod_with(&["v/b.png", "voices/x.wav"]);
    let r = check_faction(
        &format!("{HEADER}[[vehicles]]\nreskin = \"tiger\"\nbody = \"v/b.png\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("belongs to the Germans"));
    let r = check_faction(
        &format!("{HEADER}[[vehicles]]\nreskin = \"ufo\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("not a vanilla vehicle"));

    let r = check_faction(
        &format!("{HEADER}[names]\nfirst = [\"Ivan\"]\nformat = \"full\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("needs last names"));
    let r = check_faction(
        &format!("{HEADER}[names]\nlast = [\"Ivanov\"]\nlast_file = \"n.txt\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("not both"));
    let r = check_faction(
        &format!("{HEADER}[names]\nlast = [\"Ivanov\"]\nformat = \"full\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("needs first names"));

    let r = check_faction(
        &format!("{HEADER}[voices]\nfolder = \"voices\"\ndirs = {{ axis = \"voices\" }}\n"),
        dir.path(),
    );
    assert!(
        errors(&r)[0].contains("the Allies have no \"axis\" voice folder"),
        "{:?}",
        r.diagnostics
    );
    let r = check_faction(
        &format!("{HEADER}[voices]\nfill_missing = false\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("needs folder"));
}

#[test]
fn frame_lists_match_the_game() {
    let base = vanilla::frames(Side::Allied, "base");
    assert!(base.contains(&"flare7") && base.contains(&"deadBBQ") && base.contains(&"reload10"));
    let sarge = vanilla::frames(Side::Allied, "sarge");
    assert!(
        sarge.contains(&"smoking2") && !sarge.contains(&"deadBBQ") && !sarge.contains(&"flare1")
    );
    let axis = vanilla::frames(Side::Axis, "base");
    assert!(
        !axis.contains(&"jagerMove") && !axis.contains(&"analyze") && axis.contains(&"bazooka3")
    );
    assert!(vanilla::frames(Side::Axis, "volks").contains(&"jagerMove"));
    // No duplicates in any list.
    for side in [Side::Allied, Side::Axis] {
        for (v, _) in vanilla::variants(side) {
            let f = vanilla::frames(side, v);
            let set: BTreeSet<_> = f.iter().collect();
            assert_eq!(set.len(), f.len(), "{v}");
        }
    }
}

/// The editor schema repeats the vanilla lists; keep them in step.
#[test]
fn json_schema_matches_vanilla_lists() {
    let schema: serde_json::Value = serde_json::from_str(FACTION_JSON_SCHEMA).unwrap();
    let defs = &schema["definitions"];
    let list = |key: &str| -> BTreeSet<String> {
        defs[key]["enum"]
            .as_array()
            .unwrap_or_else(|| panic!("{key} enum"))
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    let set =
        |items: Vec<&str>| -> BTreeSet<String> { items.into_iter().map(String::from).collect() };

    assert_eq!(
        list("vanilla_weapon"),
        set(vanilla::WEAPONS.iter().map(|(t, _)| *t).collect())
    );
    assert_eq!(
        list("spec"),
        set(vanilla::SPECS.iter().map(|(t, _)| *t).collect())
    );
    assert_eq!(
        list("pool"),
        set(vanilla::POOLS.iter().map(|(t, _)| *t).collect())
    );
    assert_eq!(
        list("item_pool"),
        set(vanilla::ITEM_POOLS.iter().map(|(t, _)| *t).collect())
    );
    assert_eq!(list("game_item"), set(vanilla::GAME_ITEMS.to_vec()));
    assert_eq!(list("variant"), set(vanilla::ALL_VARIANTS.to_vec()));
    let mut presets: Vec<&str> = vanilla::EXPLOSION_PRESETS.iter().map(|(n, _)| *n).collect();
    presets.extend(vanilla::EXPLOSION_PRESETS.iter().map(|(_, t)| *t));
    assert_eq!(list("explosion_preset"), set(presets));
    let mut vehicles: Vec<&str> = vanilla::vehicles(Side::Allied).to_vec();
    vehicles.extend(vanilla::vehicles(Side::Axis));
    assert_eq!(list("vanilla_vehicle"), set(vehicles));
    assert_eq!(
        list("game_grenade"),
        set(vanilla::GAME_GRENADES.iter().map(|g| g.key).collect())
    );
    assert_eq!(
        list("game_ordnance"),
        set(vanilla::GAME_ORDNANCE.iter().map(|o| o.0).collect())
    );

    // Every frame passes the schema's frame pattern, and nothing else does.
    let pattern = defs["frame"]["pattern"].as_str().unwrap();
    let re = regex_lite::Regex::new(pattern).unwrap();
    for f in vanilla::all_frames() {
        assert!(re.is_match(f), "{f} rejected by schema");
    }
    for bad in ["reload11", "flare8", "walk", "smoking3"] {
        assert!(!re.is_match(bad), "{bad} accepted by schema");
    }
}

#[test]
fn one_faction_per_side() {
    let candidates = vec![
        (50, "red_a".to_string(), Side::Allied, 1),
        (60, "red_b".to_string(), Side::Allied, 2),
        (50, "axis_a".to_string(), Side::Axis, 3),
        (60, "red_c".to_string(), Side::Allied, 4),
    ];
    let (active, skipped) = pick_active(&candidates);
    assert_eq!(
        active,
        vec![("red_c".to_string(), 4), ("axis_a".to_string(), 3)]
    );
    assert_eq!(skipped.len(), 2);
    assert!(skipped.iter().all(|s| s.contains("red_c")));
}

#[test]
fn grenades_and_explosions() {
    let dir = mod_with(&["weapons/limonka.png"]);
    let ok = format!(
        "{HEADER}\n[[explosions]]\nid = \"limonka_blast\"\nbased_on = \"frag\"\nfrag_radius = 150\nstun_time = 6\n\n\
         [[ordnance]]\nid = \"limonka\"\nsprite = \"weapons/limonka.png\"\nexplosion = \"limonka_blast\"\nrange = 900\nspin = 0\nimpact = true\n\
         skill = {{ class = \"light\", slot = 2 }}\nreplaces_frag = true\n\n\
         [[ordnance]]\nid = \"spare\"\nsprite = \"weapons/limonka.png\"\nexplosion = \"contact\"\n"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    assert_eq!(f.explosions[0].id, "red_army:limonka_blast");
    assert_eq!(f.explosions[0].numbers.get("fragRadius"), Some(&150.0));
    assert_eq!(f.explosions[0].numbers.get("stunTime"), Some(&6.0));
    let g = &f.ordnance[0];
    assert_eq!(
        (g.id.as_str(), g.explosion.as_str()),
        ("red_army:limonka", "red_army:limonka_blast")
    );
    assert_eq!(
        (g.skill_class.as_deref(), g.skill_slot),
        (Some("light"), Some(2))
    );
    assert_eq!(
        g.replaces.get("frag").map(String::as_str),
        Some("allied"),
        "true: the faction's side"
    );
    assert_eq!(g.spin, Some(0.0));
    assert!(g.impact);
    assert!(!f.ordnance[1].impact);
    assert_eq!(
        f.ordnance[1].explosion, "contactExplosion",
        "a preset by name is its game tag"
    );
    assert_eq!(f.ordnance[1].spin, None);

    // spin is a thrown grenade's: never negative, left out for other kinds.
    let spun = format!(
        "{HEADER}\n[[ordnance]]\nid = \"neg\"\nsprite = \"weapons/limonka.png\"\nspin = -1\n\n\
         [[ordnance]]\nid = \"rg\"\nkind = \"rifle\"\nsprite = \"weapons/limonka.png\"\nspin = 0\n"
    );
    let r = check_faction(&spun, dir.path());
    assert!(
        errors(&r)
            .iter()
            .any(|m| m.contains("spin can't be negative")),
        "{:?}",
        errors(&r)
    );
    assert!(
        warnings(&r)
            .iter()
            .any(|m| m.contains("spin is for a thrown grenade")),
        "{:?}",
        warnings(&r)
    );

    let bad = format!(
        "{HEADER}\n[[explosions]]\nid = \"Bad Id\"\n\n[[explosions]]\nid = \"x\"\nbased_on = \"nuke\"\n\n\
         [[explosions]]\nid = \"y\"\nfrag_damage = -1\n\n\
         [[ordnance]]\nid = \"a\"\nsprite = \"weapons/missing.png\"\n\n\
         [[ordnance]]\nid = \"b\"\nsprite = \"weapons/limonka.png\"\nexplosion = \"nowhere\"\n\n\
         [[ordnance]]\nid = \"c\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"wizard\", slot = 2 }}\n\n\
         [[ordnance]]\nid = \"d\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"light\", slot = 0 }}\n\n\
         [[ordnance]]\nid = \"e\"\nsprite = \"weapons/limonka.png\"\nreplaces_frag = true\n\n\
         [[ordnance]]\nid = \"f\"\nsprite = \"weapons/limonka.png\"\nreplaces_frag = true\n\n\
         [[ordnance]]\nid = \"e\"\nsprite = \"weapons/limonka.png\"\nrange = 0\n"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("explosions[0] (Bad Id): id must use only"), "{e:?}");
    assert!(
        has("based_on \"nuke\" is not one of the game's explosions"),
        "{e:?}"
    );
    assert!(has("frag_damage can't be negative"), "{e:?}");
    assert!(has("weapons/missing.png\" not found"), "{e:?}");
    assert!(
        has("explosion \"nowhere\" is not an explosion of this faction"),
        "{e:?}"
    );
    assert!(has("\"wizard\" is not a class"), "{e:?}");
    assert!(has("slot must be 1 or more"), "{e:?}");

    // A fourth skill: its own icon and the level it comes with.
    let fourth = format!(
        "{HEADER}\n[[ordnance]]\nid = \"g4\"\nname = \"Limonka\"\nsprite = \"weapons/limonka.png\"\n\
         skill = {{ class = \"rifle\", slot = 4, unlock = 2, icon = \"weapons/limonka.png\" }}\n"
    );
    let r = check_faction(&fourth, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let g4 = &r.faction.unwrap().ordnance[0];
    assert_eq!((g4.skill_slot, g4.skill_unlock), (Some(4), Some(2)));
    assert_eq!(g4.skill_icon.as_deref(), Some("weapons/limonka.png"));
    assert_eq!(g4.name.as_deref(), Some("Limonka"));
    let bad4 = format!("{HEADER}\n[[ordnance]]\nid = \"g\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 4, unlock = 0 }}\n");
    assert!(errors(&check_faction(&bad4, dir.path()))
        .iter()
        .any(|m| m.contains("unlock must be 1 or more")));
    // Any slot, any level: slot 7 at level 6, and the game's slot 2 at level 1 with its own icon.
    let any = format!(
        "{HEADER}\n[[ordnance]]\nid = \"g7\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 7, unlock = 6 }}\n\n\
         [[ordnance]]\nid = \"g2\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 2, unlock = 1, icon = \"weapons/limonka.png\" }}\n"
    );
    let r = check_faction(&any, dir.path());
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?} {:?}",
        errors(&r),
        warnings(&r)
    );
    let o = r.faction.unwrap().ordnance;
    assert_eq!((o[0].skill_slot, o[0].skill_unlock), (Some(7), Some(6)));
    assert_eq!(
        (o[1].skill_unlock, o[1].skill_icon.as_deref()),
        (Some(1), Some("weapons/limonka.png"))
    );
    // The sprite on the blank skill button as the icon, or an icon on it.
    let framed = format!(
        "{HEADER}\n[[ordnance]]\nid = \"s1\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 1, sprite_icon = true }}\n\n\
         [[ordnance]]\nid = \"s2\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 2, icon = \"weapons/limonka.png\", backdrop = true }}\n"
    );
    let r = check_faction(&framed, dir.path());
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?} {:?}",
        errors(&r),
        warnings(&r)
    );
    let o = r.faction.unwrap().ordnance;
    assert!(o[0].skill_sprite_icon && !o[0].skill_backdrop && o[0].skill_icon.is_none());
    assert!(o[1].skill_backdrop && !o[1].skill_sprite_icon);
    let mixed = format!(
        "{HEADER}\n[[ordnance]]\nid = \"m\"\nsprite = \"weapons/limonka.png\"\n\
         skill = {{ class = \"rifle\", slot = 1, sprite_icon = true, icon = \"weapons/limonka.png\" }}\n\n\
         [[ordnance]]\nid = \"b\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 2, backdrop = true }}\n"
    );
    let r = check_faction(&mixed, dir.path());
    let w = warnings(&r);
    assert!(
        w.iter()
            .any(|m| m.contains("icon and sprite_icon are one or the other")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("for the sprite, use sprite_icon")),
        "{w:?}"
    );
    let o = r.faction.unwrap().ordnance;
    assert!(!o[0].skill_sprite_icon && !o[1].skill_backdrop);
    assert!(has("e already replaces the frag"), "{e:?}");
    assert!(has("another [[ordnance]] entry has this id"), "{e:?}");

    // Rifle grenades: the game's rifle grenade explosion unless set, and their own swap.
    let rifle = format!(
        "{HEADER}\n[[ordnance]]\nid = \"vog\"\nkind = \"rifle\"\nsprite = \"weapons/limonka.png\"\n\
         skill = {{ class = \"rifle\", slot = 2 }}\nreplaces_rifle_grenade = true\n"
    );
    let r = check_faction(&rifle, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let rg = &r.faction.unwrap().ordnance[0];
    assert_eq!(
        (rg.kind.as_str(), rg.explosion.as_str()),
        ("rifle", "rifleGrenadeExplosion")
    );
    assert!(rg.replaces.contains_key("rifle_grenade") && !rg.replaces.contains_key("frag"));
    let thrown = format!("{HEADER}\n[[ordnance]]\nid = \"t\"\nsprite = \"weapons/limonka.png\"\n");
    assert_eq!(
        check_faction(&thrown, dir.path()).faction.unwrap().ordnance[0].kind,
        "thrown"
    );
    let bad_rifle = format!(
        "{HEADER}\n[[ordnance]]\nid = \"k\"\nkind = \"catapult\"\nsprite = \"weapons/limonka.png\"\n\n\
         [[ordnance]]\nid = \"r1\"\nkind = \"rifle\"\nsprite = \"weapons/limonka.png\"\nreplaces_frag = true\n\n\
         [[ordnance]]\nid = \"t1\"\nsprite = \"weapons/limonka.png\"\nreplaces_rifle_grenade = true\n\n\
         [[ordnance]]\nid = \"r2\"\nkind = \"rifle\"\nsprite = \"weapons/limonka.png\"\nreplaces_rifle_grenade = true\n\n\
         [[ordnance]]\nid = \"r3\"\nkind = \"rifle\"\nsprite = \"weapons/limonka.png\"\nreplaces_rifle_grenade = true\n"
    );
    let e = errors(&check_faction(&bad_rifle, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("kind must be \"thrown\""), "{e:?}");
    assert!(
        has("frag takes kind = \"thrown\"; this one is \"rifle\""),
        "{e:?}"
    );
    assert!(
        has("rifle_grenade takes kind = \"rifle\"; this one is \"thrown\""),
        "{e:?}"
    );
    assert!(has("r2 already replaces the rifle grenade"), "{e:?}");

    // Mortars and artillery: no sprite needed, the game's own explosion unless set, their
    // rounds and spread, and their own swaps.
    let heavy = format!(
        "{HEADER}\n[[ordnance]]\nid = \"hvy\"\nkind = \"mortar\"\nshots = 4\nspread = 60\nreplaces_mortar = true\n\n\
         [[ordnance]]\nid = \"katyusha\"\nkind = \"artillery\"\nshots = 12\nreplaces_artillery = true\n\n\
         [[ordnance]]\nid = \"hvy2\"\nkind = \"mortar\"\nexplosion = \"heavy_mortar\"\n"
    );
    let r = check_faction(&heavy, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let gs = r.faction.unwrap().ordnance;
    assert_eq!(
        (gs[0].kind.as_str(), gs[0].explosion.as_str()),
        ("mortar", "mortarExplosion")
    );
    assert_eq!(
        (gs[0].shots, gs[0].spread, gs[0].sprite.as_deref()),
        (Some(4), Some(60.0), None)
    );
    assert!(gs[0].replaces.contains_key("mortar") && gs[1].replaces.contains_key("artillery"));
    assert_eq!(
        (gs[1].kind.as_str(), gs[1].explosion.as_str()),
        ("artillery", "artyExplosion")
    );
    assert_eq!(gs[2].explosion, "hvyExplosion", "the heavy mortar preset");
    let bad_heavy = format!(
        "{HEADER}\n[[ordnance]]\nid = \"t\"\n\n\
         [[ordnance]]\nid = \"m1\"\nkind = \"mortar\"\nshots = 0\nspread = -5\nreplaces_artillery = true\n\n\
         [[ordnance]]\nid = \"m2\"\nkind = \"mortar\"\nreplaces_mortar = true\n\n\
         [[ordnance]]\nid = \"m3\"\nkind = \"mortar\"\nreplaces_mortar = true\n"
    );
    let e = errors(&check_faction(&bad_heavy, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("a thrown grenade needs a sprite"), "{e:?}");
    assert!(has("shots must be 1 or more"), "{e:?}");
    assert!(has("spread can't be negative"), "{e:?}");
    assert!(has("artillery takes kind = \"artillery\""), "{e:?}");
    assert!(has("m2 already replaces the mortar"), "{e:?}");
    let odd = format!(
        "{HEADER}\n[[ordnance]]\nid = \"t\"\nsprite = \"weapons/limonka.png\"\nshots = 3\n"
    );
    assert!(warnings(&check_faction(&odd, dir.path()))
        .iter()
        .any(|m| m.contains("shots and spread are for a mortar")));

    // Air strikes and drops: their own plane, a drop's contents and no explosion, the bombing
    // and strafing swaps apart.
    let air = format!(
        "{HEADER}\n[[ordnance]]\nid = \"il2\"\nkind = \"airstrike\"\nplane = \"weapons/limonka.png\"\n\
         replaces_bombing = true\n\n\
         [[ordnance]]\nid = \"yak\"\nkind = \"airstrike\"\nexplosion = \"strafe\"\nreplaces_strafing = true\n\n\
         [[ordnance]]\nid = \"lend_lease\"\nkind = \"drop\"\ncontents = [\"loot_ration\", \"loot_medPack\"]\n\
         shots = 4\nreplaces_drop = true\n"
    );
    let r = check_faction(&air, dir.path());
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?} {:?}",
        errors(&r),
        warnings(&r)
    );
    let gs = r.faction.unwrap().ordnance;
    assert_eq!(
        (gs[0].explosion.as_str(), gs[0].plane.as_deref()),
        ("bombExplosion", Some("weapons/limonka.png"))
    );
    assert!(gs[0].replaces.contains_key("bombing") && !gs[0].replaces.contains_key("strafing"));
    assert_eq!(gs[1].explosion, "flakExplosion", "the strafe preset");
    assert!(gs[1].replaces.contains_key("strafing"));
    assert_eq!(
        (gs[2].explosion.as_str(), gs[2].contents.len(), gs[2].shots),
        ("", 2, Some(4))
    );
    assert!(gs[2].replaces.contains_key("supply_drop"));
    let bad_air = format!(
        "{HEADER}\n[[ordnance]]\nid = \"d\"\nkind = \"drop\"\nexplosion = \"bomb\"\ncontents = [\"medkit\"]\nspread = 5\n\n\
         [[ordnance]]\nid = \"t\"\nsprite = \"weapons/limonka.png\"\nplane = \"weapons/limonka.png\"\ncontents = [\"loot_ration\"]\n\n\
         [[ordnance]]\nid = \"m\"\nkind = \"mortar\"\nreplaces_drop = true\n\n\
         [[ordnance]]\nid = \"a1\"\nkind = \"airstrike\"\nreplaces_bombing = true\n\n\
         [[ordnance]]\nid = \"a2\"\nkind = \"airstrike\"\nreplaces_bombing = true\n"
    );
    let r = check_faction(&bad_air, dir.path());
    let (e, w) = (errors(&r), warnings(&r));
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&w, "a drop has no explosion"), "{w:?}");
    assert!(
        has(&w, "\"medkit\" is not one of the game's loot names"),
        "{w:?}"
    );
    assert!(has(&w, "a drop lands on the spot"), "{w:?}");
    assert!(has(&w, "plane is for an air strike or a drop"), "{w:?}");
    assert!(has(&w, "contents are for a drop"), "{w:?}");
    assert!(
        has(
            &e,
            "supply_drop takes kind = \"drop\"; this one is \"mortar\""
        ),
        "{e:?}"
    );
    assert!(has(&e, "a1 already replaces the bombing runs"), "{e:?}");

    // On the Axis side a class skill is never used: a warning.
    let axis = "schema = 1\nid = \"axis_army\"\nname = \"Axis Army\"\nreplaces = \"axis\"\n\n\
         [[ordnance]]\nid = \"g\"\nsprite = \"weapons/limonka.png\"\nskill = { class = \"light\", slot = 2 }\n";
    let r = check_faction(axis, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(
        warnings(&r).iter().any(|w| w.contains("never used")),
        "{:?}",
        warnings(&r)
    );
}

#[test]
fn skills_change_replace_move_remove_and_add() {
    let dir = mod_with(&["weapons/limonka.png", "icons/flare.png"]);
    let ok = format!(
        "{HEADER}\n[[ordnance]]\nid = \"limonka\"\nsprite = \"weapons/limonka.png\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 1\nname = \"Flare\"\ndescription = \"light up the night\"\nicon = \"icons/flare.png\"\ncooldown = 30\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 3\ngame = \"light:3\"\n\n\
         [[skills]]\nclass = \"light\"\nslot = 2\nremove = true\n\n\
         [[skills]]\nclass = \"light\"\nslot = 3\nunlock = 1\n\n\
         [[skills]]\nclass = \"medic\"\nslot = 4\ngame = 1\nunlock = 4\n\n\
         [[skills]]\nclass = \"medic\"\nslot = 5\nordnance = \"limonka\"\nunlock = 5\n"
    );
    let r = check_faction(&ok, dir.path());
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?} {:?}",
        errors(&r),
        warnings(&r)
    );
    let s = r.faction.unwrap().skills;
    assert_eq!(s.len(), 6);
    assert_eq!(
        (s[0].name.as_deref(), s[0].icon.as_deref(), s[0].cooldown),
        (Some("Flare"), Some("icons/flare.png"), Some(30.0))
    );
    assert_eq!(
        (s[1].game_class.as_deref(), s[1].game_slot),
        (Some("light"), Some(3))
    );
    assert!(s[2].remove);
    assert_eq!(s[3].unlock, Some(1));
    assert_eq!(
        (s[4].game_class.as_deref(), s[4].game_slot, s[4].unlock),
        (Some("medic"), Some(1), Some(4))
    );
    assert_eq!(s[5].ordnance.as_deref(), Some("red_army:limonka"));

    let bad = format!(
        "{HEADER}\n[[ordnance]]\nid = \"g\"\nsprite = \"weapons/limonka.png\"\nskill = {{ class = \"rifle\", slot = 2 }}\n\n\
         [[skills]]\nclass = \"wizard\"\nslot = 1\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 0\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 2\nname = \"x\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 4\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 5\ngame = 1\nremove = true\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 6\ngame = \"light:9\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 7\nordnance = \"nowhere\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 8\ngame = 1\nunlock = 0\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 9\ngame = \"comms:1\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 1\nremove = true\ncooldown = 5\n"
    );
    let r = check_faction(&bad, dir.path());
    let (e, w) = (errors(&r), warnings(&r));
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "\"wizard\" is not a class"), "{e:?}");
    assert!(has(&e, "slot must be 1 or more"), "{e:?}");
    assert!(has(&e, "already takes rifle skill 2"), "{e:?}");
    assert!(
        has(
            &e,
            "skill 4 is a new skill; it needs game, ordnance or buff"
        ),
        "{e:?}"
    );
    assert!(
        has(&e, "game, ordnance, buff and remove are one or the other"),
        "{e:?}"
    );
    assert!(has(&e, "a game skill is 1, 2 or 3"), "{e:?}");
    assert!(has(&e, "\"nowhere\" is not an [[ordnance]] entry"), "{e:?}");
    assert!(has(&e, "unlock must be 1 or more"), "{e:?}");
    assert!(
        has(
            &w,
            "the radio operator's calls go through only for radio operators"
        ),
        "{w:?}"
    );
    assert!(has(&w, "a removed skill shows nothing"), "{w:?}");

    // An ordnance's sprite, or an icon, on the blank skill button.
    let framed = format!(
        "{HEADER}\n[[ordnance]]\nid = \"limonka\"\nsprite = \"weapons/limonka.png\"\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 1\nordnance = \"limonka\"\nsprite_icon = true\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 2\nicon = \"icons/flare.png\"\nbackdrop = true\n\n\
         [[skills]]\nclass = \"rifle\"\nslot = 3\ngame = 1\nsprite_icon = true\n\n\
         [[skills]]\nclass = \"medic\"\nslot = 1\nbackdrop = true\n"
    );
    let r = check_faction(&framed, dir.path());
    let w = warnings(&r);
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(has(&w, "sprite_icon is for a skill with ordnance"), "{w:?}");
    assert!(
        has(&w, "for an ordnance's sprite, use sprite_icon"),
        "{w:?}"
    );
    assert_eq!(w.len(), 2, "{w:?}");
    let s = r.faction.unwrap().skills;
    assert!(s[0].sprite_icon && !s[0].backdrop);
    assert!(s[1].backdrop && !s[1].sprite_icon);
    assert!(!s[2].sprite_icon && !s[3].backdrop);
}

#[test]
fn rank_names() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}\n[ranks]\nsoldier = [\"Gvardeyets\", \"Gv. Yefreitor\", \"Gv. Ml. Serzhant\", \"Gv. Serzhant\"]\n\
         officer = [\"Ml. Leytenant\"]\nrecruit = \"Prizyvnik\"\n"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let ranks = r.faction.unwrap().ranks.unwrap();
    assert_eq!(ranks.soldier.len(), 4);
    assert_eq!(ranks.officer, vec!["Ml. Leytenant".to_string()]);
    assert_eq!(ranks.recruit.as_deref(), Some("Prizyvnik"));
    assert_eq!(ranks.cadet, None);
    let none = check_faction(HEADER, dir.path());
    assert!(none.faction.unwrap().ranks.is_none());

    let bad = format!("{HEADER}\n[ranks]\nsoldier = [\"a\", \"b\", \"c\", \"d\", \"e\"]\nofficer = [\" \"]\ncadet = \"\"\n");
    let e = errors(&check_faction(&bad, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("ranks.soldier: the game has four ranks"), "{e:?}");
    assert!(has("ranks.officer: a rank name can't be empty"), "{e:?}");
    assert!(has("ranks.cadet: a rank name can't be empty"), "{e:?}");
    let unknown = format!("{HEADER}\n[ranks]\nprivate = \"x\"\n");
    assert!(
        !errors(&check_faction(&unknown, dir.path())).is_empty(),
        "an unknown key is an error"
    );
}

#[test]
fn sprite_sizes() {
    let dir = mod_with(&["misc/rank_1.png", "misc/flag.png"]);
    let ok = format!(
        "{HEADER}\n[sprites]\nflag = \"misc/flag.png\"\nrank_1 = {{ file = \"misc/rank_1.png\", size = [18, 22] }}\n\
         spec_rifle = {{ scale = 0.5 }}\nrank_2 = {{ like = \"rank_1\" }}\nrank_3 = {{ file = \"misc/rank_1.png\" }}\n"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    assert_eq!(
        f.sprites.get("flag").map(String::as_str),
        Some("misc/flag.png")
    );
    assert_eq!(
        f.sprites.get("rank_1").map(String::as_str),
        Some("misc/rank_1.png")
    );
    assert_eq!(
        f.sprites.get("rank_3").map(String::as_str),
        Some("misc/rank_1.png"),
        "a table with only a file"
    );
    assert!(
        !f.sprites.contains_key("spec_rifle"),
        "a size alone replaces no file"
    );
    assert_eq!(
        f.sprite_sizes.get("rank_1").and_then(|s| s.size),
        Some([18.0, 22.0])
    );
    assert_eq!(
        f.sprite_sizes.get("spec_rifle").and_then(|s| s.scale),
        Some(0.5)
    );
    assert_eq!(
        f.sprite_sizes
            .get("rank_2")
            .and_then(|s| s.like.clone())
            .as_deref(),
        Some("rank_1")
    );
    assert!(!f.sprite_sizes.contains_key("flag") && !f.sprite_sizes.contains_key("rank_3"));

    let bad = format!(
        "{HEADER}\n[sprites]\na = {{ size = [18, 22], scale = 2.0 }}\nb = {{}}\nc = {{ size = [0, 22] }}\n\
         d = {{ like = \"d\" }}\ne = {{ file = \"misc/missing.png\", size = [1, 1] }}\n"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("sprites.a: give one of size, scale and like"), "{e:?}");
    assert!(has("sprites.b: needs a file, a size or a place"), "{e:?}");
    assert!(
        has("sprites.c: sizes and scales must be more than 0"),
        "{e:?}"
    );
    assert!(has("sprites.d: like must name another image"), "{e:?}");
    assert!(has("misc/missing.png"), "{e:?}");
}

#[test]
fn grenade_reskins() {
    let dir = mod_with(&[
        "gear/pwm.png",
        "gear/pwm_pack.png",
        "gear/pwm_loot.png",
        "gear/stick.png",
        "gear/rg.png",
    ]);
    let ok = format!(
        "{HEADER}
[sprites]
pack_frag = \"gear/stick.png\"
loot_contactFrag = {{ draw_size = [20, 30] }}

         [[ordnance]]
reskin = \"contact_frag\"
sprite = \"gear/pwm.png\"
pack_sprite = \"gear/pwm_pack.png\"
         loot_sprite = \"gear/pwm_loot.png\"
description = \"PWM, an anti-tank grenade.\"

         [[ordnance]]
reskin = \"stick_frag\"
sprite = \"gear/stick.png\"
pack_sprite = \"gear/pwm_pack.png\"

         [[ordnance]]
reskin = \"at_grenade\"
sprite = \"gear/rg.png\"
loot_sprite = \"gear/pwm.png\"

         [[ordnance]]
reskin = \"rifle_grenade\"
sprite = \"gear/rg.png\"
pack_sprite = \"gear/rg.png\"
description = \"x\"
range = 300.0
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    let warned = |s: &str| w.iter().any(|m| m.contains(s));
    assert!(
        warned("pack_sprite: [sprites] sets pack_frag too; that one is used"),
        "{w:?}"
    );
    assert!(
        warned("flies as its loot image, so sprite and loot_sprite are one image"),
        "{w:?}"
    );
    assert!(
        warned("the rifle grenade is not drawn on soldiers"),
        "{w:?}"
    );
    assert!(
        warned("rifle grenade is never loot, so the game shows no text"),
        "{w:?}"
    );
    assert!(warned("range is left out"), "{w:?}");
    let f = r.faction.unwrap();
    let sprite = |g: &str| f.sprites.get(g).map(String::as_str);
    assert_eq!(sprite("contactFragPart"), Some("gear/pwm.png"));
    assert_eq!(sprite("pack_contactFrag"), Some("gear/pwm_pack.png"));
    assert_eq!(sprite("loot_contactFrag"), Some("gear/pwm_loot.png"));
    assert_eq!(sprite("fragVc"), Some("gear/stick.png"));
    assert_eq!(
        sprite("pack_frag"),
        Some("gear/stick.png"),
        "[sprites] keeps its image"
    );
    assert_eq!(
        sprite("loot_atGrenade"),
        Some("gear/rg.png"),
        "sprite wins the shared image"
    );
    assert_eq!(sprite("rifleGrenade"), Some("gear/rg.png"));
    assert_eq!(
        f.text.get("lootText_contactFrag").map(String::as_str),
        Some("PWM, an anti-tank grenade.")
    );
    assert!(
        f.sprite_sizes.contains_key("loot_contactFrag"),
        "[sprites] sizes the reskin's image"
    );
    assert!(f.ordnance.is_empty(), "a reskin adds no ordnance");

    let text_wins = format!(
        "{HEADER}
[text]
lootText_smoke = \"mine\"

[[ordnance]]
reskin = \"smoke\"
description = \"theirs\"
"
    );
    let r = check_faction(&text_wins, dir.path());
    assert!(warnings(&r).iter().any(
        |m| m.contains("text.lootText_smoke: an [[ordnance]] reskin's description sets it too")
    ));
    assert_eq!(
        r.faction
            .unwrap()
            .text
            .get("lootText_smoke")
            .map(String::as_str),
        Some("mine")
    );

    let bad = format!(
        "{HEADER}
[[ordnance]]
reskin = \"potato\"

[[ordnance]]
reskin = \"molotov\"
id = \"m\"

         [[ordnance]]
reskin = \"smoke\"
description = \"a\"

[[ordnance]]
reskin = \"smoke\"
description = \"b\"

         [[ordnance]]
sprite = \"gear/pwm.png\"
"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("the game has no grenade \"potato\"; a reskin names one of frag, stick_frag, contact_frag"), "{e:?}");
    assert!(has("use either reskin or id, not both"), "{e:?}");
    assert!(
        has("the smoke grenade is reskinned more than once"),
        "{e:?}"
    );
    assert!(has("ordnance[4]: needs id"), "{e:?}");

    let nothing = format!(
        "{HEADER}
[[ordnance]]
reskin = \"frag\"

[[ordnance]]
id = \"g\"
sprite = \"gear/pwm.png\"
loot_sprite = \"gear/pwm.png\"
"
    );
    let w = warnings(&check_faction(&nothing, dir.path()));
    assert!(
        w.iter().any(|m| m.contains("(reskin frag): sets nothing")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("pack_sprite and loot_sprite are for a reskin")),
        "{w:?}"
    );
}

#[test]
fn sprite_places() {
    let dir = mod_with(&["misc/rank_1.png"]);
    let ok = format!(
        "{HEADER}\n[sprites]\nrank_1 = {{ file = \"misc/rank_1.png\", offset = [3, -2], rotate = 90, flip = \"x\" }}\n\
         spec_rifle = {{ scale = 0.5, rotate = -12.5 }}\nflag = {{ flip = \"xy\" }}\nrank_2 = {{ draw_size = [20, 24] }}\n"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let one = f
        .sprite_sizes
        .get("rank_1")
        .expect("a file with a place has a rule");
    assert_eq!(
        (one.offset, one.rotate, one.flip.as_deref(), one.size),
        (Some([3.0, -2.0]), Some(90.0), Some("x"), None)
    );
    assert_eq!(
        f.sprites.get("rank_1").map(String::as_str),
        Some("misc/rank_1.png")
    );
    let rifle = f.sprite_sizes.get("spec_rifle").unwrap();
    assert_eq!((rifle.scale, rifle.rotate), (Some(0.5), Some(-12.5)));
    assert_eq!(
        f.sprite_sizes
            .get("flag")
            .and_then(|s| s.flip.clone())
            .as_deref(),
        Some("xy"),
        "a place alone"
    );
    assert!(!f.sprites.contains_key("flag"));
    assert_eq!(
        f.sprite_sizes.get("rank_2").and_then(|s| s.draw_size),
        Some([20.0, 24.0]),
        "a draw size alone"
    );

    let bad = format!("{HEADER}\n[sprites]\na = {{ flip = \"z\" }}\n");
    let e = errors(&check_faction(&bad, dir.path()));
    assert!(
        e.iter()
            .any(|m| m.contains("sprites.a: flip is \"x\", \"y\" or \"xy\", not \"z\"")),
        "{e:?}"
    );
    for shape in ["offset = [1]", "rotate = \"left\"", "draw_size = [0, 4]"] {
        let bad = format!("{HEADER}\n[sprites]\nb = {{ {shape} }}\n");
        assert!(
            !errors(&check_faction(&bad, dir.path())).is_empty(),
            "{shape} is refused"
        );
    }
}

#[test]
fn sarge_title() {
    let dir = mod_with(&[]);
    let ok = format!("{HEADER}\n[ranks]\nsarge = \"Starshina\"\n");
    let r = check_faction(&ok, dir.path());
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?} {:?}",
        errors(&r),
        warnings(&r)
    );
    assert_eq!(
        r.faction.unwrap().ranks.unwrap().sarge.as_deref(),
        Some("Starshina")
    );
    let empty = format!("{HEADER}\n[ranks]\nsarge = \"\"\n");
    assert!(errors(&check_faction(&empty, dir.path()))
        .iter()
        .any(|m| m.contains("ranks.sarge: a rank name can't be empty")));
    let axis = "schema = 1\nid = \"heer\"\nname = \"Heer\"\nreplaces = \"axis\"\n\n[ranks]\nsarge = \"Feldwebel\"\n";
    let r = check_faction(axis, dir.path());
    assert!(
        warnings(&r)
            .iter()
            .any(|m| m.contains("the Sarge is the Allies'")),
        "{:?}",
        warnings(&r)
    );
    assert_eq!(r.faction.unwrap().ranks.unwrap().sarge, None);
}

#[test]
fn contact_grenade_swap() {
    let dir = mod_with(&["misc/pwm.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"pwm\"
sprite = \"misc/pwm.png\"
explosion = \"faust\"
impact = true
         replaces = \"contact_frag\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let g = &r.faction.unwrap().ordnance[0];
    assert!(g.replaces.contains_key("contact_frag") && !g.replaces.contains_key("frag"));
    let two = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
sprite = \"misc/pwm.png\"
replaces = \"contact_frag\"

         [[ordnance]]
id = \"b\"
sprite = \"misc/pwm.png\"
replaces = [\"contact_frag\"]

         [[ordnance]]
id = \"c\"
kind = \"mortar\"
replaces = \"contact_frag\"
"
    );
    let e = errors(&check_faction(&two, dir.path()));
    assert!(
        e.iter()
            .any(|m| m.contains("already replaces the contact grenade")),
        "{e:?}"
    );
    assert!(
        e.iter().any(|m| m
            .contains("contact_frag takes kind = \"thrown\" or \"rifle\"; this one is \"mortar\"")),
        "{e:?}"
    );
}

#[test]
fn intro_promotion_skill_and_weapon_traits() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[intro]
date = \"October 24, 1943\"
unit = \"Razvedvzvod\"
lines = [\"Red Army Mod loaded!\"]

[ranks]
promotion_skill = [5, 5, 5]

[[weapons]]
tag = \"ptrd\"
based_on = \"boysRifle\"
kind = \"at_rifle\"

[[weapons]]
tag = \"mosinBramit\"
based_on = \"springfield\"
suppressed = true
reveal_chance = 2.5

[[weapons]]
reskin = \"stenMKVI\"
reveal_chance = 1

[weapon_kinds.at_rifle]
like = \"boysRifle\"
ammo = \"magazine\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(
        warnings(&r)
            .iter()
            .all(|m| m.contains("without top_sprite")),
        "{:?}",
        warnings(&r)
    );
    let f = r.faction.unwrap();
    let intro = f.intro.unwrap();
    assert_eq!(intro.date.as_deref(), Some("October 24, 1943"));
    assert_eq!(intro.unit.as_deref(), Some("Razvedvzvod"));
    assert_eq!(intro.lines, vec!["Red Army Mod loaded!".to_string()]);
    assert_eq!(f.ranks.unwrap().promotion_skill, vec![5, 5, 5]);
    let w = |t: &str| f.weapons.iter().find(|w| w.tag == t).unwrap().clone();
    let ptrd = w("ptrd").behaviour;
    assert_eq!(ptrd.ammo, Some(AmmoMode::Magazine));
    assert_eq!(
        ptrd.when_empty,
        Some(WhenEmpty::Reload),
        "ammo brings its own when_empty"
    );
    assert_eq!(ptrd.heavy_hits, Some(true), "like the Boys rifle");
    assert_eq!(w("ptrd").kind.as_deref(), Some("at_rifle"));
    assert_eq!(w("mosinBramit").behaviour.suppressed, Some(true));
    assert_eq!(w("mosinBramit").behaviour.reveal_chance, Some(2.5));
    assert_eq!(
        w("stenMKVI").behaviour.reveal_chance,
        Some(1.0),
        "the Sten is suppressed already"
    );
    assert!(
        w("stenMKVI").behaviour.ammo.is_none(),
        "unset properties stay the game's"
    );

    // The Axis side: no landing and no promotions.
    let axis = ok.replace("replaces = \"allied\"", "replaces = \"axis\"");
    let r = check_faction(&axis, dir.path());
    let wn = warnings(&r);
    let has = |s: &str| wn.iter().any(|m| m.contains(s));
    assert!(has("intro.date: the landing is the Allies'"), "{wn:?}");
    assert!(has("intro.unit: the landing is the Allies'"), "{wn:?}");
    assert!(
        has("ranks.promotion_skill: promotions are the Allies'"),
        "{wn:?}"
    );
    let f = r.faction.unwrap();
    let intro = f.intro.unwrap();
    assert_eq!((intro.date, intro.unit), (None, None));
    assert_eq!(intro.lines.len(), 1, "lines show for either side");
    assert!(f.ranks.unwrap().promotion_skill.is_empty());

    // Mistakes.
    let bad = format!(
        "{HEADER}
[intro]
date = \" \"

[ranks]
promotion_skill = [5, 5, 5, 5]

[[weapons]]
tag = \"pps\"
based_on = \"m3\"
ammo = \"charges\"
reveal_chance = 150
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "intro.date can't be empty"), "{e:?}");
    assert!(has(&e, "promoted three times"), "{e:?}");
    assert!(has(&e, "reveal_chance must be 0 to 100"), "{e:?}");
    assert!(has(&e, "a weapon that isn't an AT rifle"), "{e:?}");
    assert!(
        has(&wn, "reveal_chance only applies to a suppressed weapon"),
        "{wn:?}"
    );
    let neg = format!("{HEADER}\n[ranks]\npromotion_skill = [-5]\n");
    assert!(has(
        &errors(&check_faction(&neg, dir.path())),
        "each gain must be 0 to 100"
    ));
    let empty = format!("{HEADER}\n[intro]\n");
    let r = check_faction(&empty, dir.path());
    assert!(has(&warnings(&r), "intro: sets nothing"));
    assert!(r.faction.unwrap().intro.is_none());
    let class = format!(
        "{HEADER}
[[weapons]]
tag = \"x\"
based_on = \"m1\"
ammo = \"charges\"
stats = {{ class = \"atRifle\" }}
"
    );
    assert!(
        errors(&check_faction(&class, dir.path())).is_empty(),
        "class = atRifle makes it an AT rifle"
    );
}

#[test]
fn weapon_kinds() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[weapon_kinds.quiet]
like = \"stenMKVI\"
reveal_chance = 2

[weapon_kinds.item_rifle]
when_empty = \"switch_back\"

[[weapons]]
tag = \"quiet_rifle\"
based_on = \"springfield\"
kind = \"quiet\"

[[weapons]]
tag = \"loud_quiet\"
based_on = \"m3\"
kind = \"quiet\"
suppressed = false

[[weapons]]
tag = \"pz_main\"
based_on = \"pz39\"
ammo = \"magazine\"
when_empty = \"switch_back\"

[[weapons]]
tag = \"boys_item\"
based_on = \"boysRifle\"
kind = \"item_rifle\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let wn = warnings(&r);
    assert!(
        wn.iter().all(|m| m.contains("without top_sprite")),
        "{wn:?}"
    );
    let f = r.faction.unwrap();
    let b = |t: &str| {
        f.weapons
            .iter()
            .find(|w| w.tag == t)
            .unwrap()
            .behaviour
            .clone()
    };
    let q = b("quiet_rifle");
    assert_eq!((q.suppressed, q.reveal_chance), (Some(true), Some(2.0)));
    assert_eq!(
        q.ammo,
        Some(AmmoMode::Magazine),
        "like copies all of the Sten's behaviour"
    );
    assert_eq!(q.heavy_hits, Some(false));
    let l = b("loud_quiet");
    assert_eq!(
        l.suppressed,
        Some(false),
        "a weapon's own key wins over its kind"
    );
    assert_eq!(
        l.reveal_chance, None,
        "and reveal_chance goes with suppressed"
    );
    let p = b("pz_main");
    assert_eq!(
        (p.ammo, p.when_empty),
        (Some(AmmoMode::Magazine), Some(WhenEmpty::SwitchBack))
    );
    let i = b("boys_item");
    assert_eq!(
        (i.ammo, i.when_empty),
        (Some(AmmoMode::Charges), Some(WhenEmpty::SwitchBack)),
        "an AT rifle's ammo is filled in from its class"
    );

    let bad = format!(
        "{HEADER}
[weapon_kinds.\"bad name\"]
ammo = \"magazine\"

[weapon_kinds.odd]
like = \"laser\"

[weapon_kinds.spare]
heavy_hits = true

[weapon_kinds.empty]

[weapon_kinds.charge_reload]
ammo = \"charges\"
when_empty = \"reload\"

[[weapons]]
tag = \"a\"
based_on = \"boysRifle\"
kind = \"missing\"

[[weapons]]
tag = \"b\"
based_on = \"boysRifle\"
kind = \"odd\"

[[weapons]]
tag = \"c\"
based_on = \"boysRifle\"
kind = \"charge_reload\"

[[weapons]]
tag = \"d\"
based_on = \"m1\"
when_empty = \"switch_back\"

[[weapons]]
tag = \"e\"
based_on = \"m1\"
kind = \"empty\"
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "a kind's name uses only letters"), "{e:?}");
    assert!(
        has(
            &e,
            "weapon_kinds.odd.like: \"laser\" is not a game weapon tag"
        ),
        "{e:?}"
    );
    assert!(has(&e, "there is no [weapon_kinds.missing]"), "{e:?}");
    assert!(
        !has(&e, "there is no [weapon_kinds.odd]"),
        "reported once: {e:?}"
    );
    assert!(has(&e, "can't reload"), "{e:?}");
    assert!(has(&wn, "weapon_kinds.spare: no weapon uses it"), "{wn:?}");
    assert!(has(&wn, "weapon_kinds.empty: sets nothing"), "{wn:?}");
    assert!(has(&wn, "so its soldiers reload it"), "{wn:?}");
    let unknown = format!("{HEADER}\n[weapon_kinds.x]\nprimary_at = true\n");
    assert!(!errors(&check_faction(&unknown, dir.path())).is_empty());
    let ammo = format!("{HEADER}\n[[weapons]]\nreskin = \"m1\"\nammo = \"belt\"\n");
    assert!(!errors(&check_faction(&ammo, dir.path())).is_empty());
}

#[test]
fn weapon_behaviour_keys_pickups_and_ordnance() {
    let dir = mod_with(&["gear/rocket.png"]);
    let ok = format!(
        "{HEADER}
[[explosions]]
id = \"big_bang\"
based_on = \"faust\"

[[ordnance]]
id = \"rocket\"
sprite = \"gear/rocket.png\"
explosion = \"faust\"
impact = true

[weapon_kinds.launcher]
like = \"m1\"
fires = \"rocket\"
casing = \"none\"
tracer = \"heavy\"
counts_as = \"lmg\"

[[weapons]]
tag = \"bazooka\"
based_on = \"m1\"
kind = \"launcher\"

[[weapons]]
tag = \"ptrd_pickup\"
based_on = \"boysRifle\"
replaces_pickup = \"boysRifle\"
vehicle_burst = \"big_bang\"

[[weapons]]
tag = \"night_rifle\"
based_on = \"m1\"
night_sight = true
pellets = true
close_range = true
gibs = true
armor_hit = true
miss_morale = true
breaks_trees = true
vehicle_burst = \"faust\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let b = |t: &str| {
        f.weapons
            .iter()
            .find(|w| w.tag == t)
            .unwrap()
            .behaviour
            .clone()
    };
    let z = b("bazooka");
    assert_eq!(
        z.fires.as_deref(),
        Some("red_army:rocket"),
        "as the ordnance is registered"
    );
    assert_eq!(
        (z.casing, z.tracer, z.counts_as),
        (Some(Casing::None), Some(Tracer::Heavy), Some(CountsAs::Lmg))
    );
    assert_eq!(z.pellets, Some(false), "like m1 sets every key");
    assert_eq!(
        b("ptrd_pickup").vehicle_burst.as_deref(),
        Some("red_army:big_bang")
    );
    assert_eq!(
        b("night_rifle").vehicle_burst.as_deref(),
        Some("faustExplosion"),
        "a preset by its game name"
    );
    assert_eq!(
        f.spawn_swap.get("boysRifle").map(String::as_str),
        Some("ptrd_pickup")
    );
    let p = f.weapons.iter().find(|w| w.tag == "ptrd_pickup").unwrap();
    assert_eq!(p.replaces_pickup.as_deref(), Some("boysRifle"));

    let bad = format!(
        "{HEADER}
[spawn_swap]
pz39 = \"m1\"

[[ordnance]]
id = \"shell\"
kind = \"mortar\"
explosion = \"mortar\"

[[weapons]]
tag = \"a\"
based_on = \"m1\"
fires = \"shell\"
vehicle_burst = \"kaboom\"

[[weapons]]
tag = \"b\"
based_on = \"m1\"
fires = \"from_lua\"
replaces_pickup = \"m1\"

[[weapons]]
tag = \"c\"
based_on = \"pz39\"
replaces_pickup = \"pz39\"

[[weapons]]
reskin = \"boysRifle\"
replaces_pickup = \"boysRifle\"

[[weapons]]
tag = \"d\"
based_on = \"boysRifle\"
ammo = \"magazine\"
replaces_pickup = \"boysRifle\"
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "a weapon fires a thrown one"), "{e:?}");
    assert!(
        has(
            &e,
            "vehicle_burst: \"kaboom\" is not one of the game's explosions"
        ),
        "{e:?}"
    );
    assert!(
        has(
            &e,
            "replaces_pickup: \"m1\" is not one of the game's pick-up AT rifles"
        ),
        "{e:?}"
    );
    assert!(has(&e, "but the pz39 pick-up already becomes m1"), "{e:?}");
    assert!(has(&e, "replaces_pickup is for a new weapon"), "{e:?}");
    assert!(
        has(
            &wn,
            "\"from_lua\" is not an [[ordnance]] id of this faction"
        ),
        "{wn:?}"
    );
    assert!(has(&wn, "is never put down"), "{wn:?}");
    let enum_bad = format!("{HEADER}\n[[weapons]]\nreskin = \"m1\"\ncasing = \"brass\"\n");
    assert!(!errors(&check_faction(&enum_bad, dir.path())).is_empty());
}

#[test]
fn game_behaviour_matches_the_runtime_lists() {
    // The Lua runtime keeps the same lists as vanilla.rs; both come from the game's weaponCreator.
    let lua = include_str!("../../../qm-core/src/patch/weapons_runtime.lua");
    for t in vanilla::SMGS
        .iter()
        .chain(vanilla::LMGS.iter())
        .chain(vanilla::AT_RIFLES.iter())
    {
        assert!(
            lua.contains(&format!("\"{t}\"")),
            "{t} is in weapons_runtime.lua"
        );
        assert!(vanilla::is_weapon(t), "{t} is a game weapon");
    }
    let b = vanilla::game_behaviour("tommy");
    assert_eq!(
        (b.casing, b.counts_as),
        (Some(Casing::SmallShell), Some(CountsAs::Smg))
    );
    let s = vanilla::game_behaviour("shotgun");
    assert_eq!(
        (s.pellets, s.close_range, s.casing),
        (Some(true), Some(true), Some(Casing::ShotgunShell))
    );
}

#[test]
fn fires_chance_rounds_and_rifle_ordnance() {
    let dir = mod_with(&["gear/rg.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"rg\"
kind = \"rifle\"
sprite = \"gear/rg.png\"
explosion = \"rifle_grenade\"

[weapon_kinds.underbarrel]
fires = \"rg\"
fires_chance = 25
fires_ammo = 3

[[weapons]]
tag = \"ugl_rifle\"
based_on = \"m1\"
kind = \"underbarrel\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let b = &f.weapons[0].behaviour;
    assert_eq!(
        b.fires.as_deref(),
        Some("red_army:rg"),
        "a rifle ordnance is fine"
    );
    assert_eq!((b.fires_chance, b.fires_ammo), (Some(25.0), Some(3)));

    let bad = format!(
        "{HEADER}
[[weapons]]
tag = \"a\"
based_on = \"m1\"
fires = \"from_lua\"
fires_chance = 120
fires_ammo = 0

[[weapons]]
tag = \"b\"
based_on = \"m1\"
fires_chance = 50
fires_ammo = 2
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "fires_chance must be 0 to 100"), "{e:?}");
    assert!(has(&e, "fires_ammo must be at least 1"), "{e:?}");
    assert!(has(&wn, "only apply with fires"), "{wn:?}");
}

#[test]
fn both_sides_in_one_file() {
    let dir = mod_with(&["gear/pwm.png", "v/tiger.png"]);
    let ok = format!(
        "{HEADER}
[[weapons]]
tag = \"k98_east\"
based_on = \"k98\"

[[ordnance]]
id = \"pwm\"
sprite = \"gear/pwm.png\"
explosion = \"faust\"
impact = true
speed = 450
replaces = \"contact_frag\"

[[ordnance]]
id = \"rg42\"
sprite = \"gear/pwm.png\"
explosion = \"frag\"
replaces = \"frag\"
sides = \"allied\"

[axis]
side_name = \"German\"
spawn_swap = {{ k98 = \"k98_east\" }}
ranks = {{ soldier = [\"Schuetze\"], sarge = \"Feldwebel\" }}

[[axis.vehicles]]
reskin = \"tiger\"
body = \"v/tiger.png\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let wn = warnings(&r);
    assert_eq!(
        wn.iter()
            .filter(|m| m.contains("without top_sprite"))
            .count(),
        1,
        "a shared warning is given once: {wn:?}"
    );
    assert!(
        wn.iter()
            .any(|m| m.contains("axis.ranks.sarge: the Sarge is the Allies'")),
        "a half's own warning is prefixed: {wn:?}"
    );
    let allied = r.faction.as_ref().unwrap();
    let axis = r.other.as_ref().unwrap();
    assert_eq!((allied.replaces, axis.replaces), (Side::Allied, Side::Axis));
    assert_eq!(axis.id, allied.id, "one id for both halves");
    assert_eq!(
        axis.name, "Red Army",
        "the half's name defaults to the faction's"
    );
    assert_eq!(axis.side_name.as_deref(), Some("German"));
    assert_eq!(
        axis.spawn_swap.get("k98").map(String::as_str),
        Some("k98_east")
    );
    assert!(
        allied.spawn_swap.is_empty(),
        "the halves keep their own swaps"
    );
    assert_eq!(axis.vehicles.len(), 1);
    assert!(
        axis.weapons.iter().any(|w| w.tag == "k98_east"),
        "each half has the shared part until picked"
    );
    let pwm = allied
        .ordnance
        .iter()
        .find(|g| g.id == "red_army:pwm")
        .unwrap();
    assert_eq!(
        pwm.replaces.get("contact_frag").map(String::as_str),
        Some("both"),
        "true: every side held"
    );
    assert_eq!(pwm.speed, Some(450.0));
    let rg = allied
        .ordnance
        .iter()
        .find(|g| g.id == "red_army:rg42")
        .unwrap();
    assert_eq!(rg.replaces.get("frag").map(String::as_str), Some("allied"));
    assert_eq!(r.halves().count(), 2);

    // The side the file replaces can't have a half, and shared keys can't go in one.
    let same = format!("{HEADER}\n[allied]\nname = \"x\"\n");
    assert!(errors(&check_faction(&same, dir.path()))
        .iter()
        .any(|m| m.contains("[allied]: this file replaces the Allies")));
    let shared = format!("{HEADER}\n[axis]\nname = \"x\"\n[[axis.weapons]]\nreskin = \"k98\"\n");
    let e = errors(&check_faction(&shared, dir.path()));
    assert!(
        e.iter()
            .any(|m| m.contains("axis.weapons: weapons is the whole faction's")),
        "{e:?}"
    );
    // A half's error fails the whole faction.
    let bad = format!("{HEADER}\n[axis]\nclasses = {{ rifle = {{ name = \"x\" }} }}\n");
    let r = check_faction(&bad, dir.path());
    assert!(
        errors(&r).iter().any(|m| m.contains("axis.classes")),
        "{:?}",
        errors(&r)
    );
    assert!(r.faction.is_none() && r.other.is_none());
}

#[test]
fn ordnance_side_words_and_speed() {
    let dir = mod_with(&["gear/g.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
sprite = \"gear/g.png\"
explosion = \"frag\"
replaces = \"contact_frag\"
sides = \"both\"

[[ordnance]]
id = \"b\"
sprite = \"gear/g.png\"
explosion = \"frag\"
replaces = {{ frag = \"allied\" }}

[[ordnance]]
id = \"c\"
sprite = \"gear/g.png\"
explosion = \"smoke\"
replaces = [\"frag\", \"molotov\"]
sides = \"axis\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let infos: Vec<String> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Info)
        .map(|d| d.message.clone())
        .collect();
    assert!(
        infos
            .iter()
            .any(|m| m.contains("for the Germans, a side this faction doesn't replace")),
        "a side the faction doesn't replace is noted: {infos:?}"
    );
    let f = r.faction.unwrap();
    let get = |id: &str| {
        f.ordnance
            .iter()
            .find(|g| g.id == format!("red_army:{id}"))
            .unwrap()
            .clone()
    };
    assert_eq!(
        get("a").replaces.get("contact_frag").map(String::as_str),
        Some("both")
    );
    assert_eq!(
        get("b").replaces.get("frag").map(String::as_str),
        Some("allied")
    );
    assert_eq!(
        get("c").replaces.get("frag").map(String::as_str),
        Some("axis"),
        "one entry per side is fine"
    );
    assert_eq!(
        get("c").replaces.get("molotov").map(String::as_str),
        Some("axis"),
        "a list"
    );
    assert_eq!(
        get("c").explosion,
        "smoke",
        "one of the game's grenade effects"
    );

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
sprite = \"gear/g.png\"
explosion = \"frag\"
replaces = \"frag\"
sides = \"both\"
speed = 0

[[ordnance]]
id = \"b\"
sprite = \"gear/g.png\"
explosion = \"frag\"
replaces = \"frag\"
sides = \"allied\"

[[ordnance]]
id = \"m\"
kind = \"mortar\"
explosion = \"mortar\"
speed = 300
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(
        has(
            &e,
            "already replaces the frag (each side's own) for the Allies"
        ),
        "{e:?}"
    );
    assert!(has(&e, "speed must be more than 0"), "{e:?}");
    assert!(has(&warnings(&r), "speed is for a thrown or rifle grenade"));
    let word = format!("{HEADER}\n[[ordnance]]\nid = \"a\"\nsprite = \"gear/g.png\"\nexplosion = \"frag\"\nreplaces = \"frag\"
sides = \"everyone\"
");
    assert!(
        !errors(&check_faction(&word, dir.path())).is_empty(),
        "not a side"
    );
    let name = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
sprite = \"gear/g.png\"
replaces = \"banana\"
"
    );
    assert!(has(
        &errors(&check_faction(&name, dir.path())),
        "the game has no ordnance \"banana\""
    ));
    let old = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
sprite = \"gear/g.png\"
replaces_frag = \"axis\"
"
    );
    assert!(
        !errors(&check_faction(&old, dir.path())).is_empty(),
        "the old keys take true only"
    );
}

#[test]
fn prone_melee_and_vehicle_damage() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[weapon_kinds.bayonet_rifle]
like = \"m1\"
melee_damage = [10, 50]
melee_skill = 10

[[weapons]]
tag = \"m44\"
based_on = \"m1\"
kind = \"bayonet_rifle\"
melee_defense = 5

[[weapons]]
tag = \"ptrd\"
based_on = \"boysRifle\"
prone = true
vehicle_damage = {{ armor_1 = [20, 50], armor_2 = 4, puma = [8, 18] }}

[[weapons]]
reskin = \"m1\"
melee_damage = -2
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let m44 = &f.weapons[0].behaviour;
    assert_eq!(m44.melee_damage, Some(Dice::Range([10.0, 50.0])));
    assert_eq!(
        (m44.melee_skill, m44.melee_defense),
        (Some(10.0), Some(5.0))
    );
    let ptrd = &f.weapons[1].behaviour;
    assert_eq!(ptrd.prone, Some(true));
    let v = ptrd.vehicle_damage.as_ref().unwrap();
    assert_eq!(v.get("puma"), Some(&Dice::Range([8.0, 18.0])));
    assert_eq!(v.get("armor_2"), Some(&Dice::Fixed(4.0)));
    assert_eq!(
        f.weapons[2].behaviour.melee_damage,
        Some(Dice::Fixed(-2.0)),
        "a penalty"
    );
    let json = serde_json::to_value(ptrd).unwrap();
    assert_eq!(
        json["vehicle_damage"]["armor_1"],
        serde_json::json!([20.0, 50.0])
    );

    let bad = format!(
        "{HEADER}
[[weapons]]
reskin = \"m1\"
melee_damage = [50, 10]
melee_skill = 150
vehicle_damage = {{ armor_x = 5, tank = 3, armor_1 = -4, puma = 6 }}
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("melee_damage") && m.contains("smaller number second")),
        "{e:?}"
    );
    assert!(
        e.iter().any(|m| m.contains("vehicle_damage.armor_x")),
        "{e:?}"
    );
    assert!(
        wn.iter().any(|m| m.contains("vehicle_damage.tank")),
        "a variant another mod adds: {wn:?}"
    );
    assert!(
        e.iter()
            .any(|m| m.contains("vehicle_damage.armor_1") && m.contains("less than 0")),
        "{e:?}"
    );
    assert!(wn.iter().any(|m| m.contains("melee_skill = 150")), "{wn:?}");
}

#[test]
fn buffs_from_weapons_skills_and_classes() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[buffs.heavy_round]
penetration = 35
soft_skin_bonus = 10

[buffs.inspired]
like = \"rally\"
name = \"Inspired\"
time = 20
stack = false

[weapon_kinds.at_rifle]
like = \"boysRifle\"
buff = \"heavy_round\"

[[weapons]]
tag = \"ptrd\"
based_on = \"boysRifle\"
kind = \"at_rifle\"

[[weapons]]
reskin = \"m1\"
buff = {{ penetration = 5 }}

[classes.rifle]
buff = \"valor\"

[[skills]]
class = \"medic\"
slot = 4
buff = \"inspired\"
buff_radius = 150
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    assert_eq!(
        f.buffs["red_army:heavy_round"].stats.get("penetration"),
        Some(&35.0)
    );
    assert_eq!(f.buffs["red_army:inspired"].name, "Inspired");
    assert_eq!(
        f.weapons[0].behaviour.buff,
        Some(BuffRef::Name("red_army:heavy_round".into())),
        "from the kind"
    );
    assert_eq!(
        f.weapons[1].behaviour.buff,
        Some(BuffRef::Name("red_army:weapon_m1".into())),
        "in place"
    );
    assert!(f.buffs.contains_key("red_army:weapon_m1"));
    assert_eq!(
        f.classes["rifle"].buff.as_deref(),
        Some("valor"),
        "a game buff"
    );
    let s = &f.skills[0];
    assert_eq!(
        (s.buff.as_deref(), s.buff_radius),
        (Some("red_army:inspired"), Some(150.0))
    );
    let json = serde_json::to_value(&f.buffs["red_army:heavy_round"]).unwrap();
    assert_eq!(json["penetration"], serde_json::json!(35.0));

    let bad = format!(
        "{HEADER}
[buffs.x]
like = \"nap\"
time = \"forever\"
wings = 3

[[skills]]
class = \"medic\"
slot = 4
buff = \"from_lua\"
buff_targets = \"friends\"
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    assert!(e.iter().any(|m| m.contains("buffs.x.like")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("buffs.x.time")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("buffs.x.wings")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("buff_targets")), "{e:?}");
    assert!(wn.iter().any(|m| m.contains("from_lua")), "{wn:?}");
}

#[test]
fn vehicle_stats_deflect_and_swap() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
name = \"T-34/85\"
stats = {{ health = 220, reload_time = 8, smoke = [1, 3] }}
scale = {{ speed = 1.2 }}
deflect = 30
deflect_behind = 5

[[vehicles]]
reskin = \"jeep\"
swap = {{ weasel = 2, none = 1 }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let t = &f.vehicles[0].tweak;
    assert_eq!(t.stats["health"], Dice::Fixed(220.0));
    assert_eq!(t.stats["smoke"], Dice::Range([1.0, 3.0]));
    assert_eq!((t.deflect, t.deflect_behind), (Some(30.0), Some(5.0)));
    assert_eq!(t.scale["speed"], 1.2);
    assert_eq!(f.vehicles[1].tweak.swap["weasel"], 2);
    let json = serde_json::to_value(&f.vehicles[0]).unwrap();
    assert_eq!(json["deflect"], serde_json::json!(30.0));
    assert_eq!(json["stats"]["smoke"], serde_json::json!([1.0, 3.0]));

    let bad = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
stats = {{ wings = 2, armor = 3, health = [300, 200] }}
scale = {{ speed = -1 }}
deflect = 120

[[vehicles]]
reskin = \"jeep\"
swap = \"tank\"

[[vehicles]]
reskin = \"stuart\"
swap = \"r35\"

[[vehicles]]
reskin = \"m10\"
swap = \"tiger\"

[[vehicles]]
reskin = \"weaselBoxed\"
swap = \"jeep\"
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    for want in [
        "stats.wings",
        "stats.armor",
        "stats.health",
        "scale.speed",
        "deflect",
        "\"tank\" is not a vehicle",
        "placed at a spot",
        "never spawns \"weaselBoxed\"",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    assert!(wn.iter().any(|m| m.contains("other side")), "{wn:?}");

    // qm.toml [vehicles]: tags and groups.
    let table: BTreeMap<String, VehicleTweak> = toml::from_str(
        "[all]\nscale = { health = 1.1 }\n[axis]\ndeflect = 10\n[bike]\nswap = \"kubel\"\n[nothing]\ndeflect = 1\n[allied]\nswap = \"jeep\"\n",
    )
    .unwrap();
    let (out, diags) = check_vehicles(&table);
    assert_eq!(out["all"].scale["health"], 1.1);
    assert_eq!(out["bike"].swap["kubel"], 1);
    let msgs: Vec<_> = diags.iter().map(|d| d.message.clone()).collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("\"nothing\" is not a game vehicle")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| m.contains("only one vehicle can be swapped")),
        "{msgs:?}"
    );
}

#[test]
fn ordnance_walls_and_scatter_keys() {
    let dir = mod_with(&["satchel.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"satchel\"
sprite = \"satchel.png\"
wall_immune = 0.5
wall_pass = 60
wall_pass_range = [100, 300]
scatter = [0.2, 0.05]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let o = &f.ordnance[0];
    assert_eq!((o.wall_immune, o.wall_pass), (Some(0.5), Some(60.0)));
    assert_eq!(o.wall_pass_range, Some([100.0, 300.0]));
    assert_eq!(o.scatter, Some(Scatter::ByExperience([0.2, 0.05])));

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"satchel\"
sprite = \"satchel.png\"
wall_pass = 150
wall_pass_range = [300, 100]
scatter = 3

[[ordnance]]
id = \"barrage\"
kind = \"artillery\"
wall_immune = 1
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in ["wall_pass:", "wall_pass_range", "scatter"] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    assert!(
        warnings(&r)
            .iter()
            .any(|m| m.contains("a artillery has none") || m.contains("artillery has none")),
        "{:?}",
        warnings(&r)
    );
}

#[test]
fn perks_new_and_the_games() {
    let dir = mod_with(&["icons/party.png"]);
    let ok = format!(
        "{HEADER}
[perks.party_member]
name = \"Party Member\"
text = \"Does not break on the front line.\"
icon = \"icons/party.png\"
buff = {{ pin_resist = 30 }}
weight = 2
classes = [\"rifle\", \"gunner\"]

[perks.avenger]
remove = true

[perks.slugger]
text = \"throws farther\"
buff = \"valor\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let p = &f.perks["party_member"];
    assert_eq!(p.game, None);
    assert_eq!(p.icon.as_deref(), Some("icons/party.png"));
    assert_eq!(p.buff.as_deref(), Some("red_army:perk_party_member"));
    assert!(f.buffs.contains_key("red_army:perk_party_member"));
    assert_eq!(f.perks["avenger"].game, Some(5));
    assert!(f.perks["avenger"].remove);
    assert_eq!(f.perks["slugger"].buff.as_deref(), Some("valor"));

    let bad = format!(
        "{HEADER}
[perks.nameless]
text = \"no name\"

[perks.fake]
name = \"Fake\"
remove = true
weight = -1
classes = [\"wizard\"]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "perks.nameless: a new perk needs a name",
        "remove is for one of the game's perks",
        "weight",
        "\"wizard\"",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let table: BTreeMap<String, PerkDef> =
        toml::from_str("[mentor]\nweight = 0\n[x]\nname = \"X\"\nbuff = { wings = 1 }\n").unwrap();
    let msgs: Vec<_> = check_perks(&table).into_iter().map(|d| d.message).collect();
    assert!(
        msgs.iter().any(|m| m.contains("perks.x.buff.wings")),
        "{msgs:?}"
    );
}

#[test]
fn abilities_new_and_the_games() {
    let dir = mod_with(&["icons/katyusha.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"katyusha\"
kind = \"artillery\"
shots = 12

[abilities.katyusha]
name = \"Katyusha\"
text = \"A rocket barrage on the spot you click.\"
icon = \"icons/katyusha.png\"
ordnance = \"katyusha\"
per_rarity = {{ shots = 4, cooldown = -60 }}

[abilities.tank_riders]
name = \"Tank riders\"
vehicle = \"sherman\"
minutes = 4

[abilities.ura]
name = \"Ura!\"
buff = {{ pin_resist = 50, time = 20 }}

[abilities.mortars]
remove = true

[abilities.spotter_plane]
weight = 3
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let k = &f.abilities["katyusha"];
    assert_eq!(k.ordnance.as_deref(), Some("red_army:katyusha"));
    assert_eq!(k.per_rarity["shots"], 4.0);
    assert_eq!(
        f.abilities["ura"].buff.as_deref(),
        Some("red_army:ability_ura")
    );
    assert_eq!(f.abilities["mortars"].game, Some(5));
    assert_eq!(f.abilities["spotter_plane"].weight, Some(3.0));

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"nade\"
sprite = \"icons/katyusha.png\"

[abilities.a]
name = \"A\"
ordnance = \"nade\"

[abilities.b]
name = \"B\"
vehicle = \"r35\"

[abilities.c]
name = \"C\"
vehicle = \"sherman\"
buff = \"valor\"
per_rarity = {{ speed = 1 }}

[abilities.d]
remove = true
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "abilities.a.ordnance",
        "abilities.b.vehicle",
        "one of ordnance, vehicle or buff",
        "per_rarity.speed",
        "abilities.d: remove is for",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}

#[test]
fn conditions_new_and_the_games() {
    let dir = mod_with(&["icons/mud.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"corps_barrage\"
kind = \"artillery\"

[conditions.rasputitsa]
title = \"RASPUTITSA\"
text = \"The roads are mud.\"
icon = \"icons/mud.png\"
like = [\"rainy_day\", 5]
buffs = {{ both = {{ move_bonus = -20 }} }}
vehicle_swap = {{ sherman = \"none\", panzer4 = {{ none = 1, panzer4 = 1 }} }}
loot = [{{ item = \"loot_panzerFaust\", count = 4 }}]
ordnance = [{{ id = \"corps_barrage\", count = 2, at = \"enemy\" }}]

[conditions.replacements]
remove = true

[conditions.barrage]
title = \"HEAVY BARRAGE\"
weight = 2
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let c = &f.conditions["rasputitsa"];
    assert_eq!(c.like, vec![4, 5]);
    assert_eq!(c.buffs["both"], "red_army:condition_rasputitsa_both");
    assert_eq!(c.vehicle_swap["sherman"]["none"], 1);
    assert_eq!(c.ordnance[0].id, "red_army:corps_barrage");
    assert_eq!(c.loot[0].at, "start");
    assert_eq!(f.conditions["replacements"].game, Some(7));
    assert_eq!(f.conditions["barrage"].weight, Some(2.0));

    let bad = format!(
        "{HEADER}
[conditions.x]
text = \"no title\"
like = [\"sunny\", 99]
buffs = {{ everyone = \"valor\" }}
loot = [{{ item = \"loot_beer\", at = \"moon\" }}]
ordnance = [{{ id = \"nope\" }}]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "needs a title",
        "\"sunny\"",
        "99",
        "buffs.everyone",
        "loot[0].at",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}

#[test]
fn vehicle_variants_of_the_sides_vehicles() {
    let dir = mod_with(&[
        "vehicles/t34/body.png",
        "vehicles/t34/debris1.png",
        "vehicles/t34/debris2.png",
    ]);
    let ok = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
weight = 1

[[vehicle_variants]]
of = \"sherman\"
id = \"t34_76\"
weight = 3
name = \"T-34/76\"
body = \"vehicles/t34/body.png\"
debris = \"vehicles/t34/debris\"
parts = {{ SecondTurret1 = \"vehicles/t34/body.png\" }}
stats = {{ health = 180 }}
deflect = 20

[[weapons]]
reskin = \"boysRifle\"
vehicle_damage = {{ t34_76 = [1, 5] }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let v = &f.vehicle_variants[0];
    assert_eq!(
        (v.of.as_str(), v.id.as_str(), v.weight),
        ("sherman", "t34_76", 3.0)
    );
    assert_eq!(v.parts["Body"], "vehicles/t34/body.png");
    assert_eq!(v.parts["SecondTurret1"], "vehicles/t34/body.png");
    assert_eq!(v.debris.len(), 2);
    assert_eq!(v.tweak.deflect, Some(20.0));
    assert_eq!(f.vehicles[0].weight, Some(1.0));

    let bad = format!(
        "{HEADER}
[[vehicle_variants]]
of = \"tiger\"
id = \"x\"

[[vehicle_variants]]
of = \"sherman\"
id = \"stuart\"

[[vehicle_variants]]
of = \"sherman\"
id = \"a\"

[[vehicle_variants]]
of = \"stuart\"
id = \"a\"
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "belongs to the Germans",
        "a game vehicle's tag",
        "used twice",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}
