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
drumMag = {{ file = \"misc/drum.png\", new = true }}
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
    assert!(warnings(&r).iter().any(|w| w.contains("18 place(s)")));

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
    // A gun in an item pool is side_<tag>; the bare tag is called out by name.
    let r = check_faction(
        &format!(
            "{HEADER}[[weapons]]\ntag = \"x\"\nbased_on = \"m3\"\n\n[pools.supply]\nadd = [\"x\", \"side_x\", \"side_m1\"]\n"
        ),
        dir.path(),
    );
    let w = warnings(&r);
    assert!(
        w.iter()
            .any(|m| m.contains("\"x\" is a weapon tag") && m.contains("\"side_x\"")),
        "{w:?}"
    );
    assert!(
        !w.iter().any(|m| m.contains("not one of the game's items")),
        "{w:?}"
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
    assert!(errors(&r)[0].contains("goes in [axis.units.volks]"));
    let r = check_faction(
        &format!("{HEADER}[units.ufo]\nfolder = \"u\"\n"),
        dir.path(),
    );
    assert!(errors(&r)[0].contains("no \"ufo\" unit"));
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
    assert!(
        errors(&r)[0].contains("belongs to the Germans, so its entry goes in [[axis.vehicles]]")
    );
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

    // A unit's own names: grunt and para kept apart, french the french pool, others warned.
    let r = check_faction(
        &format!(
            "{HEADER}[names]\nlast = [\"Ivanov\"]\nunits = {{ grunt = {{ last = [\"Hassan\"] }}, para = {{ first = [\"Ali\"], last = [\"Karim\"], format = \"full\" }}, french = {{ last = [\"Martin\"] }}, sarge = {{ last = [\"X\"] }} }}\n"
        ),
        dir.path(),
    );
    let names = r.faction.as_ref().unwrap().names.clone().unwrap();
    assert_eq!(names.units["grunt"].last, vec!["Hassan"]);
    assert_eq!(names.units["para"].first, vec!["Ali"]);
    assert!(!names.units.contains_key("french") && !names.units.contains_key("sarge"));
    assert_eq!(names.french.unwrap().last, vec!["Martin"]);
    assert!(
        warnings(&r)
            .iter()
            .any(|w| w.contains("names.units.sarge:")),
        "{:?}",
        r.diagnostics
    );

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

/// [voices] as sound lines, by the game's file names (any letter case): a set's numbered
/// recordings all picked from, a single line by its own file's name (bestOfUs.wav is the
/// game's newGuy), a set named by its files' prefix (fs_1.wav: enemyFJ); without fill_missing
/// each recording for its own number; a recording no game line takes is said.
#[test]
fn voices_become_sound_lines_by_the_games_file_names() {
    let dir = mod_with(&[
        "vo/Contact1.wav",
        "vo/contact7.ogg",
        "vo/bestOfUs.wav",
        "vo/fs_2.wav",
        "vo/reloading4.wav",
        "vo/hello.wav",
    ]);
    let lines_of = |text: &str| {
        let r = check_faction(&format!("{HEADER}{text}"), dir.path());
        let f = r.faction.clone().expect("checked");
        let lines: Vec<(String, u32, Vec<String>)> = f.voices[0]
            .lines
            .iter()
            .map(|l| (l.name.clone(), l.count, l.files.clone()))
            .collect();
        (lines, warnings(&r))
    };
    let (lines, warns) = lines_of("[voices]\nfolder = \"vo\"\n");
    let find = |n: &str| lines.iter().find(|l| l.0 == n).cloned();
    assert_eq!(
        find("contact"),
        Some((
            "contact".into(),
            35,
            vec!["vo/Contact1.wav".into(), "vo/contact7.ogg".into()]
        ))
    );
    assert_eq!(
        find("newGuy").map(|l| l.2),
        Some(vec!["vo/bestOfUs.wav".into()])
    );
    assert_eq!(
        find("enemyFJ").map(|l| l.2),
        Some(vec!["vo/fs_2.wav".into()])
    );
    // reloading4.wav fills the set, and the single the game loads from reloading1.wav.
    assert!(
        find("reloading").is_some() && find("reloadingz").is_some(),
        "{lines:?}"
    );
    assert!(
        warns
            .iter()
            .any(|w| w
                .contains("vo/hello.wav is not one of the game's voice lines in sounds/vo/allied")),
        "{warns:?}"
    );

    let (lines, _) = lines_of("[voices]\nfolder = \"vo\"\nfill_missing = false\n");
    let names: Vec<&str> = lines.iter().map(|l| l.0.as_str()).collect();
    assert!(
        names.contains(&"contact1") && names.contains(&"contact7") && !names.contains(&"contact"),
        "{names:?}"
    );
    assert!(
        !names.contains(&"reloadingz"),
        "no recording of reloading1: {names:?}"
    );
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
    // The units added in 2.4.0, from the game's own image loads.
    assert_eq!(
        vanilla::frames(Side::Allied, "grunt"),
        vanilla::frames(Side::Allied, "sarge")
    );
    for v in ["ss", "fj", "feld", "luft", "frie"] {
        assert_eq!(vanilla::frames(Side::Axis, v), axis, "{v}");
    }
    for v in ["jager", "vg", "crew"] {
        assert_eq!(
            vanilla::frames(Side::Axis, v),
            vanilla::frames(Side::Axis, "volks"),
            "{v}"
        );
    }
    for v in vanilla::UNITS_2_4_0 {
        assert!(vanilla::ALL_VARIANTS.contains(v), "{v}");
    }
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
    let re = regex::Regex::new(pattern).unwrap();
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
    // A launcher's round: the faust's explosion unless set; a sprite, one at a time.
    let launcher = format!(
        "{HEADER}\n[[ordnance]]\nid = \"at4\"\nkind = \"launcher\"\nsprite = \"weapons/limonka.png\"\n\
         skill = {{ class = \"engy\", slot = 1 }}\nspeed = 700\nscatter = 0.05\n"
    );
    let bad = format!("{launcher}\n[[ordnance]]\nid = \"bad\"\nkind = \"launcher\"\n");
    let e = errors(&check_faction(&bad, dir.path()));
    assert!(
        e.iter()
            .any(|m| m.contains("a launcher's round needs a sprite")),
        "{e:?}"
    );
    let r = check_faction(&launcher, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let at4 = &r.faction.unwrap().ordnance[0];
    assert_eq!(
        (
            at4.kind.as_str(),
            at4.explosion.as_str(),
            at4.speed,
            at4.scatter.is_some()
        ),
        ("launcher", "faustExplosion", Some(700.0), true)
    );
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
    // A guided round called in: shots is how many.
    let guided = format!("{odd}kind = \"rifle\"\nguided = true\n");
    let r = check_faction(&guided, dir.path());
    assert!(!warnings(&r).iter().any(|m| m.contains("shots")), "{r:?}");
    assert_eq!(r.faction.unwrap().ordnance[0].shots, Some(3));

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
    // The wait before a call-in and between its hits: a barrage's and an air strike's both, a
    // drop's delay alone; a mortar's are left out, and a negative one is an error.
    let timing = format!(
        "{HEADER}
[[ordnance]]
id = \"b\"
kind = \"artillery\"
delay = 2
interval = 0.5

         [[ordnance]]
id = \"s\"
kind = \"airstrike\"
delay = 0
interval = 0.25

         [[ordnance]]
id = \"d\"
kind = \"drop\"
delay = 4
interval = 1

         [[ordnance]]
id = \"m\"
kind = \"mortar\"
delay = 3
"
    );
    let r = check_faction(&timing, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    assert!(
        w.iter()
            .any(|m| m.contains("ordnance[2] (d): interval is for a barrage or an air strike"))
            && w.iter()
                .any(|m| m
                    .contains("ordnance[3] (m): delay is for a barrage, an air strike or a drop"))
            && w.len() == 2,
        "{w:?}"
    );
    let gs = r.faction.unwrap().ordnance;
    assert_eq!(
        gs.iter().map(|g| (g.delay, g.interval)).collect::<Vec<_>>(),
        vec![
            (Some(2.0), Some(0.5)),
            (Some(0.0), Some(0.25)),
            (Some(4.0), None),
            (None, None)
        ]
    );
    let negative = format!(
        "{HEADER}
[[ordnance]]
id = \"b\"
kind = \"artillery\"
interval = -1
"
    );
    assert!(errors(&check_faction(&negative, dir.path()))
        .iter()
        .any(|m| m.contains("interval can't be negative")));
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
    assert!(has("sprites.b: needs a file, a size, a place"), "{e:?}");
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
    // The war's years: one gives both, two the second for the game's 1945.
    let r = check_faction(&format!("{HEADER}\n[intro]\nyears = [2016]\n"), dir.path());
    assert_eq!(r.faction.unwrap().intro.unwrap().years, Some([2016, 2016]));
    let r = check_faction(
        &format!("{HEADER}\n[intro]\nyears = [2016, 2017]\n"),
        dir.path(),
    );
    assert_eq!(r.faction.unwrap().intro.unwrap().years, Some([2016, 2017]));
    let r = check_faction(
        &format!("{HEADER}\n[intro]\nyears = [2016, 2017, 2018]\n"),
        dir.path(),
    );
    assert!(has(&errors(&r), "intro.years: one or two years"));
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
fn era_weapon_keys() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[weapon_kinds.blade]
ranged = false
charge = true

[[weapons]]
tag = \"sabre\"
based_on = \"m1\"
kind = \"blade\"

[[weapons]]
tag = \"musket\"
based_on = \"springfield\"
reload_time = 20
muzzle_smoke = 4
volley_stagger = 1.5

[[explosions]]
id = \"ball\"
impact = true
solid_shot = true
frag_damage = 90

[abilities.fire_by_rank]
name = \"Fire by rank\"
volley = {{ weapons = [\"musket\"], stagger = 2 }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    let w = |t: &str| f.weapons.iter().find(|w| w.tag == t).unwrap().clone();
    assert_eq!(
        (w("sabre").behaviour.ranged, w("sabre").behaviour.charge),
        (Some(false), Some(true))
    );
    let m = w("musket").behaviour;
    assert_eq!(
        (m.reload_time, m.muzzle_smoke, m.volley_stagger),
        (Some(20.0), Some(4.0), Some(1.5))
    );
    let e = &f.explosions[0];
    assert!(e.impact && e.solid_shot);
    assert!(f.abilities.values().any(|a| a.volley.is_some()));

    let bad = format!(
        "{HEADER}
[[weapons]]
tag = \"slow\"
based_on = \"m1\"
reload_time = 0
muzzle_smoke = 99
charge = true

[[explosions]]
id = \"odd\"
solid_shot = true
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    let has = |l: &[String], s: &str| l.iter().any(|m| m.contains(s));
    assert!(has(&e, "reload_time: seconds a reload takes"), "{e:?}");
    assert!(has(&e, "muzzle_smoke: seconds the smoke hangs"), "{e:?}");
    assert!(has(&e, "set impact = true too"), "{e:?}");
    assert!(
        has(&wn, "only a hand-to-hand weapon (ranged = false) charges"),
        "{wn:?}"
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
fn an_entry_of_the_other_side_names_the_table_it_goes_in() {
    let dir = mod_with(&[]);
    let top = format!(
        "{HEADER}[[vehicles]]\nreskin = \"panzer4\"\n[[vehicle_variants]]\nof = \"tiger\"\nid = \"x\"\n[units.officer]\ncopy_from = \"base\"\n"
    );
    let half = format!(
        "{HEADER}[axis]\nname = \"x\"\nclasses = {{ rifle = {{ name = \"x\" }} }}\n[[axis.vehicles]]\nreskin = \"sherman\"\n[axis.units.sarge]\ncopy_from = \"base\"\n"
    );
    let axis = HEADER.replace("\"allied\"", "\"axis\"") + "[classes.rifle]\nname = \"x\"\n";
    let e: Vec<String> = [top, half, axis]
        .iter()
        .flat_map(|t| errors(&check_faction(t, dir.path())))
        .collect();
    for want in [
        "vehicles[0] (panzer4): \"panzer4\" belongs to the Germans, so its entry goes in [[axis.vehicles]] instead.",
        "vehicle_variants[0] (x).of: \"tiger\" belongs to the Germans, so this variant goes in [[axis.vehicle_variants]] instead.",
        "units.officer: \"officer\" is a unit of the Germans, so it goes in [axis.units.officer] instead.",
        "axis.vehicles[0] (sherman): \"sherman\" belongs to the Allies, so its entry goes in [[vehicles]] instead.",
        "axis.units.sarge: \"sarge\" is a unit of the Allies, so it goes in [units.sarge] instead.",
        "axis.classes: only the Allied side has player classes, so they go in [classes] instead.",
        "faction.toml: classes: only the Allied side has player classes, so they go in [allied.classes] instead.",
    ] {
        assert!(e.iter().any(|m| m.ends_with(want)), "{want}\n{e:#?}");
    }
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

    let squad = format!(
        "{HEADER}
[[skills]]
class = \"medic\"
slot = 4
buff = \"from_lua\"
buff_radius = 150
buff_targets = \"squad\"
"
    );
    let e = errors(&check_faction(&squad, dir.path()));
    assert!(!e.iter().any(|m| m.contains("buff_targets")), "{e:?}");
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

    // A wreck: one vehicle's, an image, and one the game shows.
    let table: BTreeMap<String, VehicleTweak> = toml::from_str(
        "[m20]\nwreck = \"vehicles/m20.png\"\n[axis]\nwreck = \"w.png\"\n[goliath]\nwreck = \"g.png\"\n[jeep]\nwreck = \"jeep.txt\"\n",
    )
    .unwrap();
    let (_, diags) = check_vehicles(&table);
    let msgs: Vec<_> = diags.iter().map(|d| d.message.clone()).collect();
    assert!(!msgs.iter().any(|m| m.contains("vehicles.m20")), "{msgs:?}");
    for want in [
        "vehicles.axis.wreck: a wreck is one vehicle's",
        "vehicles.goliath.wreck: the game leaves no wreck",
        "vehicles.jeep.wreck: \"jeep.txt\" is not an image",
    ] {
        assert!(msgs.iter().any(|m| m.contains(want)), "{want}: {msgs:?}");
    }
    assert_eq!(
        vanilla::wreck_left("m20").as_deref(),
        Some("greyHound_husk")
    );
    assert_eq!(vanilla::wreck_left("tiger").as_deref(), Some("tiger_husk"));
}

#[test]
fn vehicle_dismounts() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[[vehicles]]
reskin = \"halfTrack\"
dismounts = {{ unit = \"grunt\", count = [4, 6] }}

[[vehicles]]
reskin = \"deuce\"
dismounts = {{ unit = \"para\" }}

[[vehicle_variants]]
of = \"halfTrack\"
id = \"long\"
dismounts = {{ unit = \"base\", count = 8 }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let d = f.vehicles[0].dismounts.as_ref().unwrap();
    assert_eq!((d.unit.as_str(), d.count), ("grunt", Some([4, 6])));
    assert_eq!(f.vehicles[1].dismounts.as_ref().unwrap().count, None);
    let v = f.vehicle_variants[0].dismounts.as_ref().unwrap();
    assert_eq!((v.unit.as_str(), v.count), ("base", Some([8, 8])));
    let json = serde_json::to_value(&f.vehicles[0]).unwrap();
    assert_eq!(
        json["dismounts"],
        serde_json::json!({ "unit": "grunt", "count": [4, 6] })
    );

    let bad = format!(
        "{HEADER}
[[vehicles]]
reskin = \"halfTrack\"
dismounts = {{ unit = \"rifleman\" }}

[[vehicles]]
reskin = \"deuce\"
dismounts = {{ unit = \"grunt\", count = [5, 2] }}

[[vehicles]]
reskin = \"jeep\"
dismounts = {{ unit = \"grunt\", count = 30 }}
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    let wn = warnings(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("\"rifleman\" is not a unit that rides") && m.contains("grunt")),
        "{e:?}"
    );
    assert!(e.iter().any(|m| m.contains("dismounts.count")), "{e:?}");
    assert!(wn.iter().any(|m| m.contains("more than 20")), "{wn:?}");

    // qm.toml [vehicles]: by side, and either side's units for all.
    let table: BTreeMap<String, VehicleTweak> = toml::from_str(
        "[opel]\ndismounts = { unit = \"grunt\" }\n[sdkfz]\ndismounts = { unit = \"ss\", count = 3 }\n[all]\ndismounts = { unit = \"base\" }\n[deuce]\ndismounts = { unit = \"grunt\", count = 0 }\n",
    )
    .unwrap();
    let (out, diags) = check_vehicles(&table);
    let msgs: Vec<_> = diags.iter().map(|d| d.message.clone()).collect();
    for want in [
        "vehicles.opel.dismounts.unit: \"grunt\"",
        "vehicles.deuce.dismounts.count",
    ] {
        assert!(msgs.iter().any(|m| m.contains(want)), "{want}: {msgs:?}");
    }
    assert!(
        !msgs.iter().any(|m| m.contains("vehicles.sdkfz")),
        "{msgs:?}"
    );
    assert!(!msgs.iter().any(|m| m.contains("vehicles.all")), "{msgs:?}");
    assert!(out.contains_key("sdkfz"), "{out:?}");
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
fn ordnance_vehicle_damage_keys() {
    let ok = format!(
        "{HEADER}
[[vehicle_variants]]
id = \"heavy\"
of = \"sherman\"

[[ordnance]]
id = \"shell\"
kind = \"artillery\"
vehicle_damage = {{ armor_1 = 2, tiger = 0.5, heavy = 0, default = 1.5 }}
"
    );
    let dir = mod_with(&[]);
    let r = check_faction(&ok, dir.path());
    let f = r.faction.as_ref();
    let o = f.and_then(|f| f.ordnance.first());
    let vd = o.and_then(|o| o.vehicle_damage.clone()).unwrap_or_default();
    assert_eq!(
        vd.get("tiger").copied().zip(vd.get("default").copied()),
        Some((0.5, 1.5)),
        "{:?} {:?}",
        errors(&r),
        vd
    );
    assert_eq!(vd.get("armor_1"), Some(&2.0));

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"shell\"
kind = \"artillery\"
vehicle_damage = {{ tiger = -1, \"armor_x\" = 1, \"Bad Tag\" = 1 }}

[[ordnance]]
id = \"crate\"
kind = \"drop\"
vehicle_damage = {{ default = 2 }}
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("vehicle_damage.tiger: a multiplier")),
        "{e:?}"
    );
    assert!(
        e.iter()
            .any(|m| m.contains("vehicle_damage.armor_x: a key is") && m.contains("or default")),
        "{e:?}"
    );
    assert!(
        warnings(&r)
            .iter()
            .any(|m| m.contains("vehicle_damage is for what explodes")),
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
        "per_rarity.speed",
        "abilities.d: remove is for",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}

#[test]
fn ability_kinds_are_checked() {
    let abilities: BTreeMap<String, AbilityDef> = toml::from_str(
        r#"
[air_ambulance]
name = "Air ambulance"
heal = { radius = 200 }
uses = 2
[qrf]
name = "QRF"
reinforce = { soldiers = [{ unit = "grunt", class = "rifle", count = 6 }, { class = "medic" }], at = "squad" }
reveal = 30
vehicle = "sherman"
per_rarity = { reveal = 5, heal = 10 }
[spotter_plane]
uses = 1
[bad]
name = "Bad"
reveal = 0
uses = 0
heal = { amount = "most", radius = -1, at = "enemy" }
reinforce = { soldiers = [{ unit = "ss", count = 30 }, { unit = "x", class = "pilot", count = 15 }], at = "anywhere" }
[none]
name = "None"
reinforce = { soldiers = [] }
"#,
    )
    .unwrap();
    let mut diags = Vec::new();
    let m = resolve_ability(
        "abilities.air_ambulance",
        "air_ambulance",
        &abilities["air_ambulance"],
        &mut diags,
    )
    .unwrap();
    assert_eq!(m.uses, Some(2));
    assert_eq!(m.heal.as_ref().unwrap().radius, Some(200.0));
    let q = resolve_ability("abilities.qrf", "qrf", &abilities["qrf"], &mut diags).unwrap();
    assert_eq!(q.reinforce.as_ref().unwrap().soldiers[0].count, Some(6));
    assert_eq!(q.reveal, Some(30.0));
    assert_eq!(q.vehicle.as_deref(), Some("sherman"));
    let g = resolve_ability(
        "abilities.spotter_plane",
        "spotter_plane",
        &abilities["spotter_plane"],
        &mut diags,
    )
    .unwrap();
    assert_eq!((g.game, g.uses), (Some(8), Some(1)));
    assert!(diags.is_empty(), "{diags:?}");
    // What reaches the game's own ability, and what does not.
    let own: BTreeMap<String, AbilityDef> = toml::from_str(
        "[sherman]\ncooldown = 600\nsound = \"buffSound\"\nannounce = \"Armor\"\nper_rarity = { cooldown = -60 }\n[mortars]\nper_rarity = { shots = 2 }\n[westpointer]\ncooldown = 60\n",
    )
    .unwrap();
    let mut notes = Vec::new();
    for (k, a) in &own {
        assert!(resolve_ability(&format!("abilities.{k}"), k, a, &mut notes).is_some());
    }
    let notes: Vec<&str> = notes.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("abilities.mortars.per_rarity.shots does nothing here"));
    assert!(notes[1].contains("abilities.westpointer.cooldown does nothing here"));
    assert!(resolve_ability("abilities.bad", "bad", &abilities["bad"], &mut diags).is_none());
    assert!(resolve_ability("abilities.none", "none", &abilities["none"], &mut diags).is_none());
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "abilities.bad.reveal is seconds",
        "abilities.bad.uses is from 1 to 99",
        "abilities.bad.heal.amount is \"full\" or health points, not \"most\"",
        "abilities.bad.heal.radius is a distance more than 0",
        "abilities.bad.heal.at: one of click, all",
        "abilities.bad.reinforce.at: one of start",
        "abilities.bad.reinforce.soldiers[1].count is from 1 to 20",
        "abilities.bad.reinforce.soldiers[1].unit: \"ss\" is an Axis unit",
        "abilities.bad.reinforce.soldiers[2].unit: \"x\" is not a unit",
        "abilities.bad.reinforce.soldiers[2].class: \"pilot\" is not a class",
        "abilities.bad.reinforce sends 45 soldiers; 40 at most",
        "abilities.none.reinforce.soldiers names no one",
    ] {
        assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
    }
}

#[test]
fn conditions_not_with() {
    let dir = mod_with(&[]);
    let src = format!(
        "{HEADER}
[conditions.fog]
title = \"FOG\"
not_with = [\"rainy_day\", \"sun\", \"other_mod:wind\", \"nowhere\"]

[conditions.sun]
title = \"SUN\"
"
    );
    let r = check_faction(&src, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w: Vec<String> = r.diagnostics.iter().map(|d| d.message.clone()).collect();
    assert!(
        w.iter()
            .any(|m| m.contains("conditions.fog.not_with: \"nowhere\" is none of")),
        "{w:?}"
    );
    assert!(!w.iter().any(|m| m.contains("\"sun\" is none of")), "{w:?}");
    let f = r.faction.unwrap();
    assert_eq!(
        f.conditions["fog"].not_with,
        [
            "rainy_day",
            "red_army:sun",
            "other_mod:wind",
            "red_army:nowhere"
        ]
    );
    // qm.toml's: the same file's keys and the game's names are known.
    let q: BTreeMap<String, ConditionDef> = toml::from_str(
        "[a]
title = \"A\"
not_with = [\"b\", \"barrage\", \"x\"]
[b]
title = \"B\"
",
    )
    .unwrap();
    let d: Vec<String> = check_conditions(&q)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("\"x\" is none of"), "{d:?}");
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
    let like_warned = |text: &str| {
        let r = check_faction(text, dir.path());
        r.diagnostics
            .iter()
            .any(|d| d.message.contains("like does nothing on one of the game's"))
    };
    assert!(!like_warned(&ok));
    assert!(like_warned(
        &ok.replace("weight = 2", "like = \"rainy_day\"")
    ));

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

/// The where block: steps, sectors by number or name (a list, or "always" and weights), not_in;
/// errors name the sectors, and more than three always drawn in one sector is a warning.
#[test]
fn condition_call_ins() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"mortars\"
kind = \"artillery\"

[conditions.harassing_fire]
title = \"HARASSING FIRE\"
ordnance = [{{ id = \"mortars\", every = [40, 70], first = 20, times = 5, by = \"axis\", at = \"squad\" }}, {{ id = \"mortars\", every = 60, at = \"line\" }}]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let json = serde_json::to_value(&f.conditions["harassing_fire"]).unwrap();
    let o = &json["ordnance"][0];
    assert_eq!(o["every"], serde_json::json!([40.0, 70.0]), "{json}");
    assert_eq!(o["first"], 20.0);
    assert_eq!(o["times"], 5);
    assert_eq!(o["by"], "axis");
    assert_eq!(o["at"], "squad");
    assert_eq!(json["ordnance"][1]["every"], 60.0);
    assert!(json["ordnance"][1].get("by").is_none(), "{json}");

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"mortars\"
kind = \"artillery\"

[conditions.x]
title = \"X\"
ordnance = [{{ id = \"mortars\", every = 2 }}, {{ id = \"mortars\", every = [30, 10] }}, {{ id = \"mortars\", every = 30, first = -1, times = 0, by = \"enemy\" }}, {{ id = \"mortars\", at = \"bunker\" }}]
"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    for want in [
        "ordnance[0].every: 5 seconds or more",
        "ordnance[1].every: [min, max] with 5 <= min <= max",
        "ordnance[2].first: seconds, 0 or more",
        "ordnance[2].times: at least 1",
        "ordnance[2].by: \"allied\"",
        "ordnance[3].at: one of start, front, enemy, anywhere, squad, line",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }

    let lone = format!(
        "{HEADER}
[[ordnance]]
id = \"mortars\"
kind = \"artillery\"

[conditions.x]
title = \"X\"
ordnance = [{{ id = \"mortars\", times = 3 }}]
"
    );
    let w = warnings(&check_faction(&lone, dir.path()));
    assert!(
        w.iter()
            .any(|m| m.contains("first and times go with every")),
        "{w:?}"
    );
}

#[test]
fn campaign_maps() {
    let dir = mod_with(&["art/sand1.png"]);
    let ok = format!(
        "{HEADER}
[campaign]
snow = false

[[campaign.maps]]
where = {{ steps = [1, 1] }}
builder = \"ruined\"

[[campaign.maps]]
where = {{ sectors = {{ 9 = 2, aachen = 1 }} }}
builder = \"town\"
weight = 2

[[campaign.maps]]
where = {{ sectors = [\"hurtgen_forest\"] }}
snow = true
sprites = {{ bg1 = \"art/sand1.png\" }}

[[campaign.maps]]
where = {{ sectors = [\"ardenne\"] }}
snow = \"patchy\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let c = r.faction.unwrap().campaign.unwrap();
    assert_eq!(c.snow, Some(maps::Snow::Off));
    assert_eq!(c.maps.len(), 4);
    assert_eq!(c.maps[3].snow, Some(maps::Snow::Patchy));
    assert_eq!(c.maps[0].builder.as_deref(), Some("ruined"));
    assert_eq!(c.maps[1].weight, Some(2.0));
    assert_eq!(c.maps[2].snow, Some(maps::Snow::On));
    let json = serde_json::to_value(&c).unwrap();
    assert_eq!(json["snow"], false);
    assert_eq!(json["maps"][3]["snow"], "patchy");
    assert!(
        json["maps"][2]["sprites"]["bg1"]["file"]
            .as_str()
            .is_some_and(|f| f.ends_with("art/sand1.png")),
        "{json}"
    );

    let bad = format!(
        "{HEADER}
[[campaign.maps]]
builder = \"moon\"

[[campaign.maps]]
builder = \"town\"
weight = -1

[[campaign.maps]]
sprites = {{ bg1 = \"art/gone.png\" }}
"
    );
    // A faction sees no qm.toml: a name that is not the game's is taken as a map type's key.
    let w = warnings(&check_faction(&bad, dir.path()));
    assert!(
        w.iter().any(|m| m
            .contains("maps[0].builder: \"moon\" is not one of the game's map builders")
            && m.contains("taken as a map type's key")),
        "{w:?}"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    for want in ["maps[1].weight: 0 or more", "art/gone.png"] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }

    let odd = format!(
        "{HEADER}
[[campaign.maps]]
where = {{ sectors = {{ ardenne = \"always\" }} }}
builder = \"town\"

[[campaign.maps]]
where = {{ sectors = {{ 13 = \"always\" }} }}
builder = \"forest\"

[[campaign.maps]]
weight = 2

[[campaign.maps]]
where = {{ steps = [3, 4] }}
"
    );
    let w = warnings(&check_faction(&odd, dir.path()));
    for want in [
        "entries 0, 1 are all \"always\" in sector 13 (ardenne); the last one is taken",
        "maps[2]: weight picks between builders",
        "maps[3]: gives no builder, snow or sprites",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
    // The Campaign is the Allied player's: an Axis faction's is warned about.
    let axis = "schema = 1\nid = \"grey\"\nname = \"Grey\"\nreplaces = \"axis\"\n\n[campaign]\nsnow = false\n";
    let w = warnings(&check_faction(axis, dir.path()));
    assert!(
        w.iter()
            .any(|m| m.contains("the Campaign's maps are the Allied player's")),
        "{w:?}"
    );
    // The mod's own map types (its qm.toml's [map_types]) are known by name.
    std::fs::write(
        dir.path().join("qm.toml"),
        "[map_types.moon]\nname = \"Moon\"\n",
    )
    .unwrap();
    let w = warnings(&check_faction(&bad, dir.path()));
    assert!(!w.iter().any(|m| m.contains("\"moon\"")), "{w:?}");
    std::fs::remove_file(dir.path().join("qm.toml")).unwrap();
    // qm.toml's check: the same rules.
    let def: CampaignDef = toml::from_str("[[maps]]\nbuilder = \"moon\"\n").unwrap();
    assert!(check_campaign(&def, &[]).iter().any(|d| d
        .message
        .contains("\"moon\" is not one of the game's map builders")));
}

#[test]
fn condition_where() {
    let dir = mod_with(&[]);
    let ok = format!(
        "{HEADER}
[conditions.car_bombs]
title = \"CAR BOMBS\"
where = {{ sectors = {{ 6 = \"always\", brest_fortress = 3.5 }} }}

[conditions.night]
title = \"NIGHT\"
where = {{ steps = [5, 30], sectors = [3, \"st_lo\"], not_in = [\"vire\"] }}

[conditions.k_rations]
where = {{ not_in = [1] }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let w = f.conditions["car_bombs"].r#where.as_ref().unwrap();
    assert_eq!(w.always(), vec![6]);
    let json = serde_json::to_value(w).unwrap();
    assert_eq!(json["sectors"]["6"], "always", "{json}");
    assert_eq!(json["sectors"]["8"], 3.5, "{json}");
    let n = f.conditions["night"].r#where.as_ref().unwrap();
    assert_eq!(n.steps, Some([5, 30]));
    assert_eq!(serde_json::to_value(n).unwrap()["sectors"]["4"], true);
    assert_eq!(n.not_in, vec![5]);
    assert_eq!(
        f.conditions["k_rations"].r#where.as_ref().unwrap().not_in,
        vec![1]
    );

    let bad = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ steps = [30, 5], sectors = {{ 21 = \"always\", paris = 1, 3 = \"often\", 4 = -1 }}, not_in = [0] }}
"
    );
    let e = errors(&check_faction(&bad, dir.path()));
    for want in [
        "where.steps: [from, to]",
        "where.sectors.21: 21 is not a Campaign sector",
        "\"paris\" is not a Campaign sector",
        "where.sectors.3: \"always\", or a weight",
        "where.sectors.4: \"always\", or a weight",
        "where.not_in: 0 is not a Campaign sector",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let clash = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ sectors = [6], not_in = [6] }}
"
    );
    let e = errors(&check_faction(&clash, dir.path()));
    assert!(
        e.iter().any(|m| m.contains("sector 6 is in sectors too")),
        "{e:?}"
    );

    // A range that misses every sector it names never holds.
    let never = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ steps = [1, 4], sectors = [17] }}
"
    );
    let w = warnings(&check_faction(&never, dir.path()));
    assert!(w.iter().any(|m| m.contains("never holds")), "{w:?}");

    // Game modes: by QM.Mode.name(), lowercased; unknown names and clashes are errors.
    let modes = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ modes = [\"Classic\", \"trench\", \"event\", \"event:xmas\"], not_modes = [\"rush\"] }}
"
    );
    let r = check_faction(&modes, dir.path());
    assert!(errors(&r).is_empty() && warnings(&r).is_empty(), "{r:?}");
    let w = r.faction.unwrap().conditions["x"].r#where.clone().unwrap();
    assert_eq!(w.modes, ["classic", "trench", "event", "event:xmas"]);
    assert_eq!(w.not_modes, ["rush"]);
    let bad_modes = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ modes = [\"skirmish\", \"event:\", \"trench\"], not_modes = [\"trench\"] }}
"
    );
    let e = errors(&check_faction(&bad_modes, dir.path()));
    for want in [
        "where.modes: \"skirmish\" is not a game mode",
        "where.modes: \"event:\" is not a game mode",
        "a mode is in both modes and not_modes",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let lost = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
where = {{ modes = [\"classic\"], sectors = [3] }}
"
    );
    let w = warnings(&check_faction(&lost, dir.path()));
    assert!(
        w.iter().any(|m| m.contains("leaves the Campaign out")),
        "{w:?}"
    );

    // Four always in one sector, in qm.toml.
    let q: BTreeMap<String, ConditionDef> = toml::from_str(
        "[a]
title = \"A\"
where = { sectors = { 6 = \"always\" } }
[b]
title = \"B\"
where = { sectors = { 6 = \"always\" } }
[c]
title = \"C\"
where = { sectors = { 6 = \"always\" } }
[d]
title = \"D\"
where = { sectors = { operation_luttich = \"always\" } }
",
    )
    .unwrap();
    let d = check_conditions(&q);
    assert!(
        d.iter().any(|x| x
            .message
            .contains("a, b, c, d are always drawn in sector 6 (operation_luttich)")),
        "{d:?}"
    );
}

/// A condition's images while it holds: files of the faction, sized and placed as [sprites]
/// entries; a missing file leaves that image out, a bad entry is an error.
#[test]
fn condition_sprites() {
    let dir = mod_with(&["art/smoke.png", "art/dark.png"]);
    let ok = format!(
        "{HEADER}
[conditions.oil_fires]
title = \"OIL FIRES\"
sprites = {{ cloud1 = \"art/smoke.png\", cloud2 = {{ file = \"art/smoke.png\", scale = 2, offset = [0, -10] }} }}

[conditions.heavy_clouds]
sprites = {{ ground = {{ file = \"art/dark.png\", like = \"cloud1\" }} }}
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let s = &f.conditions["oil_fires"].sprites;
    assert_eq!(s["cloud1"].file, "art/smoke.png");
    assert_eq!(s["cloud1"].rule, ResolvedSpriteSize::default());
    assert_eq!(
        (s["cloud2"].rule.scale, s["cloud2"].rule.offset),
        (Some(2.0), Some([0.0, -10.0]))
    );
    let g = &f.conditions["heavy_clouds"];
    assert_eq!(g.game, Some(13));
    assert_eq!(g.sprites["ground"].rule.like.as_deref(), Some("cloud1"));
    let json = serde_json::to_value(g).unwrap();
    assert_eq!(json["sprites"]["ground"]["like"], "cloud1", "{json}");
    assert_eq!(json["sprites"]["ground"]["file"], "art/dark.png", "{json}");

    let bad = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
sprites = {{ \"not a name\" = \"art/smoke.png\", cloud1 = {{ scale = 2 }}, cloud2 = {{ file = \"art/smoke.png\", scale = 2, like = \"cloud1\" }}, cloud3 = {{ file = \"art/smoke.png\", flip = \"z\" }} }}
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "not a valid game global name",
        "sprites.cloud1: needs a file",
        "give one of size, scale and like",
        "flip is",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let gone = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
sprites = {{ cloud1 = \"art/gone.png\" }}
"
    );
    let e = errors(&check_faction(&gone, dir.path()));
    assert!(
        e.iter()
            .any(|m| m.contains("sprites.cloud1: file \"art/gone.png\" not found")),
        "{e:?}"
    );

    // qm.toml's conditions take them too (the loader resolves the files).
    let q: BTreeMap<String, ConditionDef> = toml::from_str(
        "[mud]
title = \"MUD\"
sprites = { cloud1 = { file = \"art/mud.png\", size = [0, 5] } }
",
    )
    .unwrap();
    let d = check_conditions(&q);
    assert!(
        d.iter()
            .any(|x| x.message.contains("sizes and scales must be more than 0")),
        "{d:?}"
    );
}

#[test]
fn vehicle_parts_the_game_never_draws_are_warned() {
    let dir = mod_with(&["vehicles/mrap/empty.png"]);
    let toml = format!(
        "{HEADER}
[[vehicles]]
reskin = \"halfTrack\"
parts = {{ SecondTurret = \"vehicles/mrap/empty.png\", SecondTurret2 = \"vehicles/mrap/empty.png\" }}

[[vehicle_variants]]
of = \"halfTrack\"
id = \"mrap_b\"
parts = {{ Modul1 = \"vehicles/mrap/empty.png\", Module1 = \"vehicles/mrap/empty.png\" }}
"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    assert!(
        w.iter().any(|m| m.contains("parts.SecondTurret:")
            && m.contains("no image \"halfTrackSecondTurret\"")
            && m.contains("halfTrackSecondTurret1")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("parts.Modul1:") && m.contains("halfTrackModule1")),
        "{w:?}"
    );
    assert!(
        !w.iter()
            .any(|m| m.contains("parts.SecondTurret2:") || m.contains("parts.Module1:")),
        "{w:?}"
    );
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
parts = {{ Turret = \"vehicles/t34/body.png\" }}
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
    assert_eq!(v.parts["Turret"], "vehicles/t34/body.png");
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

/// qm.toml's [[ordnance]] and [[explosions]]: checked as a faction's, with the mod's id, both
/// sides for a bare `replaces`, and messages naming qm.toml.
#[test]
fn qm_toml_ordnance_tables() {
    let dir = mod_with(&["grenades/m67.png", "icons/m67.png"]);
    let q: toml::Value = toml::from_str(
        r#"
[[explosions]]
id = "big_frag"
frag_radius = 150

[[ordnance]]
id = "m67"
sprite = "grenades/m67.png"
explosion = "big_frag"
replaces = "frag"
skill = { class = "light", slot = 4, icon = "icons/m67.png" }

[[ordnance]]
id = "barrage"
kind = "artillery"
replaces = { artillery = "axis" }
"#,
    )
    .unwrap();
    let (out, diags) = check_mod_ordnance(
        "example_mod",
        dir.path(),
        q.get("explosions"),
        q.get("ordnance"),
    );
    let out = out.unwrap_or_else(|| panic!("{diags:?}"));
    assert_eq!(out.explosions[0].id, "example_mod:big_frag");
    let m67 = &out.ordnance[0];
    assert_eq!(m67.id, "example_mod:m67");
    assert_eq!(m67.explosion, "example_mod:big_frag");
    assert_eq!(m67.replaces.get("frag").map(String::as_str), Some("both"));
    assert_eq!(m67.skill_icon.as_deref(), Some("icons/m67.png"));
    assert_eq!(
        out.ordnance[1]
            .replaces
            .get("artillery")
            .map(String::as_str),
        Some("axis")
    );

    // A missing file, a reskin and an unknown key: errors that name qm.toml, and nothing out.
    let bad: toml::Value = toml::from_str(
        r#"
[[ordnance]]
id = "nope"
sprite = "grenades/missing.png"

[[ordnance]]
reskin = "stick_frag"
"#,
    )
    .unwrap();
    let (out, diags) = check_mod_ordnance("example_mod", dir.path(), None, bad.get("ordnance"));
    assert!(out.is_none());
    let errs: Vec<&str> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message.as_str())
        .collect();
    assert!(errs.iter().all(|e| e.starts_with("qm.toml: ")), "{errs:?}");
    assert!(errs.iter().any(|e| e.contains("missing.png")), "{errs:?}");
    assert!(errs.iter().any(|e| e.contains("reskin")), "{errs:?}");
    let unknown: toml::Value = toml::from_str("[[ordnance]]\nid = \"x\"\nwings = 2\n").unwrap();
    let (out, diags) = check_mod_ordnance("example_mod", dir.path(), None, unknown.get("ordnance"));
    assert!(
        out.is_none() && diags[0].message.contains("wings"),
        "{diags:?}"
    );
}

/// The qm.toml schema takes [[ordnance]] and [[explosions]] with the faction file's entries.
#[test]
fn qm_toml_schema_has_the_ordnance_tables() {
    let s = crate::generate_qm_toml_schema();
    for key in ["ordnance", "explosions"] {
        let r = s["properties"][key]["items"]["$ref"].as_str().unwrap();
        let name = r.trim_start_matches("#/definitions/");
        assert!(s["definitions"][name].is_object(), "{key}: {r}");
    }
    // Every reference in the schema resolves.
    let text = s.to_string();
    for part in text.split("\"#/definitions/").skip(1) {
        let name = &part[..part.find('"').unwrap()];
        assert!(s["definitions"][name].is_object(), "#/definitions/{name}");
    }
}

#[test]
fn sprite_names_are_the_games() {
    let dir = mod_with(&["misc/flag.png", "misc/smoke.png"]);
    let toml = format!(
        "{HEADER}[sprites]\njeep = \"misc/flag.png\"\nexample_flag = {{ file = \"misc/flag.png\", new = true }}\ncloud1 = \"misc/smoke.png\"\n\n[conditions.fog]\ntitle = \"FOG\"\nsprites = {{ cloudl = \"misc/smoke.png\", cloud2 = {{ file = \"misc/smoke.png\", new = true }} }}\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let w = warnings(&r);
    assert!(
        w.iter().any(|m| m.contains(
            "sprites.jeep: the game has no image \"jeep\" (near: jeepBody, jeep_husk, jeepDriver, jeepGunner, jeepTurret). A new image of the mod's takes new = true"
        )),
        "{w:?}"
    );
    assert!(!w.iter().any(|m| m.contains("example_flag")), "{w:?}");
    assert!(!w.iter().any(|m| m.contains("sprites.cloud1:")), "{w:?}");
    assert!(
        w.iter().any(
            |m| m.contains("conditions.fog.sprites.cloudl: the game has no image")
                && m.contains("cloud1")
        ),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("conditions.fog.sprites.cloud2: new is for [sprites]")),
        "{w:?}"
    );
    // The new image is set all the same.
    assert!(r.faction.unwrap().sprites.contains_key("example_flag"));
}

#[test]
fn units_own_size() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/base/bazooka.png",
        "units/sarge/idle.png",
    ]);
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\nown_size = true\n\n[units.sarge]\nfolder = \"units/sarge\"\n\n[units.french]\nkeep_game = true\nown_size = true\n\n[sprites]\nallied_idle = {{ offset = [0, 2] }}\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    // base's frames, and the frames the units dressed from base wear (para's, grunt's); not
    // the sergeant's own.
    for name in [
        "allied_bazooka",
        "allied_idle",
        "para_bazooka",
        "para_idle",
        "grunt_bazooka",
        "grunt_idle",
    ] {
        assert!(f.own_size.contains(name), "{name}: {:?}", f.own_size);
    }
    for name in ["sarge_idle", "french_idle"] {
        assert!(!f.own_size.contains(name), "{name}: {:?}", f.own_size);
    }
    // own_size frames are drawn at their own size, so they are not sized as worn.
    for name in ["para_bazooka", "grunt_idle"] {
        assert!(!f.worn_from.contains_key(name), "{name}: {:?}", f.worn_from);
    }
    let w = warnings(&r);
    assert!(
        w.iter()
            .any(|m| m
                .contains("allied_idle has a [sprites] rule, which is used in place of own_size")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("copy_from and own_size are ignored")),
        "{w:?}"
    );
    let json = serde_json::to_value(&f).unwrap();
    assert!(
        json["own_size"].as_array().is_some_and(|a| a.len() == 6),
        "{}",
        json["own_size"]
    );
    // Without own_size the list is left out.
    let plain = format!("{HEADER}[units.base]\nfolder = \"units/base\"\n");
    let f = check_faction(&plain, dir.path()).faction.unwrap();
    assert!(serde_json::to_value(&f).unwrap().get("own_size").is_none());
}

#[test]
fn units_left_out_wear_base_art() {
    // Allied: base and sarge dressed; para, french and grunt take base's frames.
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/base/aim.png",
        "units/base/deadBBQ.png",
        "units/base/flare1.png",
        "units/sarge/idle.png",
    ]);
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[units.sarge]\nfolder = \"units/sarge\"\n\n[units.french]\nkeep_game = true\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    assert_eq!(f.frames["para"]["idle"], "units/base/idle.png");
    assert_eq!(f.frames["para"]["flare1"], "units/base/flare1.png");
    // First Div (grunt) wears base's art like the others, not the sergeant's. They have no
    // burnt corpse or flare frames.
    let grunt = &f.frames["grunt"];
    assert_eq!(grunt["idle"], "units/base/idle.png");
    assert_eq!(grunt["aim"], "units/base/aim.png");
    assert!(!grunt.contains_key("deadBBQ") && !grunt.contains_key("flare1"));
    // A unit with a section keeps what it has: the sergeant gets nothing from base.
    assert_eq!(f.frames["sarge"].len(), 1);
    // keep_game: the game's French.
    assert!(!f.frames.contains_key("french"));
    // Each worn frame names the game frame it was made for; a unit's own frames are not worn.
    assert_eq!(f.worn_from["para_idle"], "allied_idle");
    assert_eq!(f.worn_from["grunt_idle"], "allied_idle");
    assert_eq!(f.worn_from["grunt_aim"], "allied_aim");
    assert!(!f.worn_from.contains_key("allied_idle") && !f.worn_from.contains_key("sarge_idle"));
    let info: Vec<&str> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Info)
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        info.iter()
            .any(|m| m.contains("units: para, grunt wear your base art where base has the frame;")),
        "{info:?}"
    );
    // copy_from = "sarge" dresses them as the sergeant.
    let r = check_faction(
        &format!("{toml}\n[units.grunt]\ncopy_from = \"sarge\"\n"),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    assert_eq!(f.frames["grunt"]["idle"], "units/sarge/idle.png");
    assert_eq!(f.worn_from["grunt_idle"], "sarge_idle");

    // Axis: every unit but those with a section; jagerMove stays the game's.
    let dir = mod_with(&["units/base/idle.png", "units/base/bazooka1.png"]);
    let toml = "schema = 1\nid = \"wehr\"\nname = \"Wehr\"\nreplaces = \"axis\"\n\n[units.base]\nfolder = \"units/base\"\n\n[units.ss]\nkeep_game = true\n";
    let r = check_faction(toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    for tag in [
        "officer", "volks", "fj", "feld", "luft", "jager", "vg", "crew", "frie",
    ] {
        assert_eq!(f.frames[tag]["idle"], "units/base/idle.png", "{tag}");
        assert_eq!(
            f.frames[tag]["bazooka1"], "units/base/bazooka1.png",
            "{tag}"
        );
    }
    assert!(!f.frames["jager"].contains_key("jagerMove"));
    assert!(!f.frames.contains_key("ss"));
    assert_eq!(f.worn_from["fj_bazooka1"], "axis_bazooka1");

    // copy_from: the frames copied are worn from that unit; the unit's own are not.
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/base/bazooka1.png",
        "units/jager/idle.png",
    ]);
    let toml = "schema = 1
id = \"wehr\"
name = \"Wehr\"
replaces = \"axis\"

[units.base]
folder = \"units/base\"

[units.jager]
folder = \"units/jager\"
copy_from = \"base\"
";
    let r = check_faction(toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    assert_eq!(f.frames["jager"]["bazooka1"], "units/base/bazooka1.png");
    assert_eq!(f.worn_from["jager_bazooka1"], "axis_bazooka1");
    assert!(!f.worn_from.contains_key("jager_idle"), "{:?}", f.worn_from);

    // No base frames: nothing falls back. keep_game with frames is ignored, with a warning.
    let dir = mod_with(&["units/vg/idle.png"]);
    let toml = "schema = 1\nid = \"wehr\"\nname = \"Wehr\"\nreplaces = \"axis\"\n\n[units.vg]\nfolder = \"units/vg\"\nkeep_game = true\n";
    let r = check_faction(toml, dir.path());
    let f = r.faction.clone().unwrap();
    assert!(f.frames.is_empty(), "{:?}", f.frames);
    assert!(warnings(&r)
        .iter()
        .any(|w| w.contains("keep_game keeps the game's art")));
}

#[test]
fn copy_from_follows_the_frames_its_source_copies() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/base/aim.png",
        "units/base/fire.png",
        "units/sarge/aim.png",
        "units/grunt_idle.png",
        "units/para/idle.png",
        "units/french/aim.png",
    ]);
    // grunt -> sarge -> base, and para <-> french (a cycle).
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[units.sarge]\nfolder = \"units/sarge\"\ncopy_from = \"base\"\n\n[units.grunt]\nframes = {{ idle = \"units/grunt_idle.png\" }}\ncopy_from = \"sarge\"\n\n[units.para]\nfolder = \"units/para\"\ncopy_from = \"french\"\n\n[units.french]\nfolder = \"units/french\"\ncopy_from = \"para\"\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    let grunt = &f.frames["grunt"];
    // Its own frame wins, then the nearest source's.
    assert_eq!(grunt["idle"], "units/grunt_idle.png");
    assert_eq!(grunt["aim"], "units/sarge/aim.png");
    assert_eq!(grunt["fire"], "units/base/fire.png");
    assert_eq!(f.worn_from["grunt_aim"], "sarge_aim");
    assert_eq!(f.worn_from["grunt_fire"], "allied_fire");
    assert_eq!(f.frames["para"]["aim"], "units/french/aim.png");
    assert_eq!(f.frames["french"]["idle"], "units/para/idle.png");
    assert_eq!(f.frames["para"].len(), 2, "{:?}", f.frames["para"]);
}

#[test]
fn vehicle_chances_are_in_100() {
    let check = |k: &str, d: Dice| {
        let mut diags = Vec::new();
        let stats: BTreeMap<String, Dice> = [(k.to_string(), d)].into_iter().collect();
        let t = resolve_vehicle_tweak(
            "vehicles.deuce",
            "deuce",
            &stats,
            &BTreeMap::new(),
            None,
            None,
            None,
            None,
            &mut diags,
        );
        (t.stats.contains_key(k), diags)
    };
    let (kept, d) = check("small_arms_kill", Dice::Fixed(3.0));
    assert!(kept && d.is_empty(), "{d:?}");
    let (kept, d) = check("crew_hit", Dice::Range([10.0, 100.0]));
    assert!(kept && d.is_empty(), "{d:?}");
    let (kept, d) = check("small_arms_kill", Dice::Fixed(150.0));
    assert!(!kept && d[0].message.contains("no more than 100"), "{d:?}");
    // Other numbers may go past 100.
    let (kept, d) = check("health", Dice::Fixed(500.0));
    assert!(kept && d.is_empty(), "{d:?}");
}

#[test]
fn quartermaster_buff_numbers_are_checked() {
    let buffs: BTreeMap<String, BuffDef> = toml::from_str(
        r#"
[iotv]
time = "lasting"
plates = 2
morale_resist = 0.25
[mousehole]
wall_pass_bonus = 40
bleed_resist = 1
[bad]
plates = 1.5
morale_resist = 2
wall_pass_bonus = -150
[worse]
armour = 3
"#,
    )
    .unwrap();
    let (ok, diags) = check_buffs(&buffs);
    assert_eq!(ok["iotv"].stats["plates"], 2.0);
    assert_eq!(ok["iotv"].stats["morale_resist"], 0.25);
    assert_eq!(ok["mousehole"].stats["wall_pass_bonus"], 40.0);
    assert!(!ok.contains_key("bad") && !ok.contains_key("worse"));
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    assert!(
        text.contains(&"buffs.bad.plates is a whole number from 0 to 20."),
        "{text:?}"
    );
    assert!(
        text.contains(&"buffs.bad.morale_resist is a number from 0 to 1."),
        "{text:?}"
    );
    assert!(
        text.contains(&"buffs.bad.wall_pass_bonus is a number from -100 to 100."),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|t| t.starts_with("buffs.worse.armour: not a buff number")
                && t.contains("plates, morale_resist, bleed_resist, wall_pass_bonus, block_front")),
        "{text:?}"
    );
}

#[test]
fn auras_and_held_by_are_checked() {
    let buffs: BTreeMap<String, BuffDef> = toml::from_str(
        r#"
[lead]
pin_resist = 15
aura = { radius = 150, targets = "squad", self = false }
held_by = { classes = ["officer"], ranks = [2, 4, "recruit"], units = ["para"], side = "allied" }
[radio]
skill_bonus = 5
aura = { radius = 100 }
held_by = { vehicles = ["sherman", "bradley"] }
[bad]
pin_resist = 1
aura = { radius = 0, targets = "friends" }
held_by = { classes = ["pilot"], units = ["marines"], ranks = [5, "general"], side = "red" }
[nobody]
pin_resist = 1
held_by = {}
[parked]
pin_resist = 1
held_by = { vehicles = ["sherman"] }
"#,
    )
    .unwrap();
    let (ok, diags) = check_buffs(&buffs);
    let lead = &ok["lead"];
    assert_eq!(lead.aura.as_ref().unwrap().radius, Some(150.0));
    assert_eq!(lead.aura.as_ref().unwrap().self_, Some(false));
    assert_eq!(
        lead.held_by.as_ref().unwrap().ranks.as_ref().unwrap()[2],
        RankRef::Word("recruit".into())
    );
    assert!(ok.contains_key("radio"));
    assert!(!ok.contains_key("bad") && !ok.contains_key("nobody") && !ok.contains_key("parked"));
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "buffs.bad.aura.radius is a distance more than 0",
        "buffs.bad.aura.targets: \"friends\" is not one of allies, enemies, squad, all, objects.",
        "buffs.bad.held_by.classes: \"pilot\" is not a class",
        "buffs.bad.held_by.units: \"marines\" is not a unit",
        "buffs.bad.held_by.ranks: 5 is not a rank",
        "buffs.bad.held_by.ranks: \"general\" is not a rank",
        "buffs.bad.held_by.side: \"red\" is not a side",
        "buffs.nobody.held_by names no one",
        "buffs.parked.held_by.vehicles: a vehicle wears no buffs",
        "buffs.radio.held_by.vehicles: \"bradley\" is not one of the game's vehicles",
    ] {
        assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
    }
    // A buff written in Lua's shape comes out the same in the table QM.Buffs.define takes.
    let json = serde_json::to_value(lead).unwrap();
    assert_eq!(json["aura"]["self"], false);
    assert_eq!(json["held_by"]["classes"][0], "officer");
}

#[test]
fn object_buffs_are_checked() {
    let buffs: BTreeMap<String, BuffDef> = toml::from_str(
        r#"
[thicket]
move_bonus = -10
held_by = { objects = ["example_mod:bush"], trees = [1, 2] }
aura = { radius = 60, targets = "all", scale = 0.5, max = 3 }
[hardened]
cover = 20
sight = 30
blast_resist = 50
held_by = { groups = ["example_map:wall"] }
[engineer]
cover = 15
held_by = { classes = ["engy"] }
aura = { radius = 100, targets = "objects" }
[lava]
damage_per_second = 5
held_by = { trees = true }
aura = { radius = 40, targets = "all" }
[bad]
pin_resist = 1
held_by = { trees = [0, 12], objects = [" "] }
aura = { radius = 10, scale = -1, max = 0 }
[none]
pin_resist = 1
held_by = { trees = false }
"#,
    )
    .unwrap();
    let (ok, diags) = check_buffs(&buffs);
    for good in ["thicket", "hardened", "engineer", "lava"] {
        assert!(ok.contains_key(good), "{good}: {diags:?}");
    }
    assert!(!ok.contains_key("bad") && !ok.contains_key("none"));
    assert_eq!(ok["hardened"].stats["blast_resist"], 50.0);
    assert_eq!(ok["thicket"].aura.as_ref().unwrap().scale, Some(0.5));
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "buffs.bad.held_by.trees: 0 is not a tree type",
        "buffs.bad.held_by.trees: 12 is not a tree type",
        "buffs.bad.held_by: an empty object or group name.",
        "buffs.bad.aura.scale: the share each further holder",
        "buffs.bad.aura.max: the most holders counted",
        "buffs.none.held_by names no one",
    ] {
        assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
    }
    // In Lua's shape: trees as true or a list.
    let json = serde_json::to_value(&ok["lava"]).unwrap();
    assert_eq!(json["held_by"]["trees"], true);
    assert_eq!(json["damage_per_second"], 5.0);
}

#[test]
fn condition_numbers_darkness_and_blocks_are_checked() {
    let conds: BTreeMap<String, ConditionDef> = toml::from_str(
        r#"
[roe]
title = "Rules of engagement"
bc_mods = { allies_speed = -5, night = 1, pak88 = 2 }
darkness = 0.6
blocks = ["artillery", "airstrike"]
[netting]
title = "Street netting"
blocks = { axis = ["spotter", "supply"], both = ["armour"] }
[bad]
title = "Bad"
bc_mods = { trust = 1, wings = 2, night = 0.5 }
darkness = 1.5
blocks = { allied = ["nukes"], enemy = ["artillery"] }
"#,
    )
    .unwrap();
    let mut diags = Vec::new();
    let roe = resolve_condition("conditions.roe", "roe", &conds["roe"], &mut diags).unwrap();
    assert_eq!(roe.bc_mods["allies_speed"], -5.0);
    assert_eq!(roe.darkness, Some(0.6));
    assert_eq!(roe.blocks["allied"], vec!["artillery", "airstrike"]);
    assert!(!roe.blocks.contains_key("axis"));
    let net = resolve_condition(
        "conditions.netting",
        "netting",
        &conds["netting"],
        &mut diags,
    )
    .unwrap();
    assert_eq!(net.blocks["axis"], vec!["spotter", "supply", "armour"]);
    assert_eq!(net.blocks["allied"], vec!["armour"]);
    assert!(resolve_condition("conditions.bad", "bad", &conds["bad"], &mut diags).is_none());
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "conditions.netting.blocks.axis: the Germans call in no supply drops",
        "conditions.bad.bc_mods.trust: a condition cannot use it; the game never reads it.",
        "conditions.bad.bc_mods.wings: not one of the game's battle-condition numbers",
        "conditions.bad.bc_mods.night is 1 (on) or 0.",
        "conditions.bad.darkness is from 0 (day) to 1",
        "conditions.bad.blocks: \"nukes\" is not a call-in",
        "conditions.bad.blocks.enemy: allied, axis or both.",
    ] {
        assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
    }
    // The catalogue covers the game's 75 numbers, each once.
    let mut fields: Vec<&str> = vanilla::BC_MODS
        .iter()
        .map(|(_, f, ..)| *f)
        .chain(vanilla::BC_MODS_UNUSED.iter().map(|(_, f, _)| *f))
        .collect();
    fields.sort();
    fields.dedup();
    assert_eq!(fields.len(), 75);
}

/// `place` lists: objects from the game's catalogue, places, counts, cover, auras; `click` for
/// abilities and `where` for `[map]` only; image files and aura buffs resolved by the faction.
#[test]
fn place_lists_are_checked() {
    let ok: QmMapDef = toml::from_str(
        r#"
[[place]]
object = "sandBags"
count = 4
at = "front"
line = true
gap = 60
cover = 80
where = { steps = [5, 10] }
[[place]]
image = "logs"
at = [1200, 300]
cover = { shape = "box", value = 60, width = 40, length = 40 }
aura = { buff = { pin_resist = 20 }, radius = 150, targets = "allies" }
[[place]]
object = "car"
destroyed = "car_destroyed"
cover = false
"#,
    )
    .unwrap();
    let d = check_map(&ok, &[]);
    assert!(
        d.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "{d:?}"
    );
    assert!(d.is_empty(), "{d:?}");

    let bad: QmMapDef = toml::from_str(
        r#"
[[place]]
object = "tank"
[[place]]
count = 2
[[place]]
object = "germanBuilding"
image = "x"
[[place]]
object = "decal"
destroyed = "x"
[[place]]
object = "crate"
count = 0
at = "click"
size = 0
gap = -1
[[place]]
object = "crate"
cover = true
side = "neutral"
aura = { buff = "steady", radius = 0, targets = "friends" }
[[place]]
object = "crate"
cover = { shape = "star", value = 150, radius = 10 }
[[place]]
object = "crate"
count = 300
gap = 10
[[place]]
object = "crate"
line = true
spread = 50
cover = { shape = "round", radius = 40, width = 10 }
[[place]]
object = "rock"
cover = 20
[[place]]
object = "crate"
aura = { buff = { wings = 1 } }
[[place]]
object = "barn"
cover = 20
"#,
    )
    .unwrap();
    let d = check_map(&bad, &[]);
    let text: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "map.place[0].object: \"tank\" is not one of the game's map objects (",
        "map.place[1]: give an object (one of the game's map objects) or an image.",
        "map.place[2].image: a building is drawn as its floor and roof",
        "map.place[11].cover: a barn keeps the cover the game gives it",
        "map.place[3].destroyed: only a standing object leaves an image of the mod's when it is destroyed; a decal (deco)",
        "map.place[4].count: at least 1.",
        "map.place[4].at: one of start, front, enemy, anywhere, squad, line, or [x, y].",
        "map.place[4].size: more than 0.",
        "map.place[4].gap: more than 0.",
        "map.place[5].cover: false for none, or its value (0 to 100), or a table.",
        "map.place[5].side: allied or axis.",
        "map.place[5].aura.radius: more than 0.",
        "map.place[5].aura.targets: allies, enemies or all.",
        "map.place[6].cover.shape: sides, box or round.",
        "map.place[6].cover.value: 0 to 100.",
        "map.place[6].cover: radius is for round cover",
        "map.place[7].count: 300 objects is a lot",
        "map.place[7].gap: is for line = true",
        "map.place[8].spread: a line is laid one under another",
        "map.place[8].cover: round cover has a radius",
        "map.place[10].aura.buff.wings: not a buff number",
    ] {
        assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
    }
    // The game's rock builder lays no cover to change.
    let rock = d
        .iter()
        .find(|d| d.message.starts_with("map.place[9].cover"))
        .unwrap_or_else(|| panic!("{text:?}"));
    assert_eq!(rock.severity, DiagnosticSeverity::Warning);

    // A condition's or an ability's objects come with it: no `where`; `click` for abilities.
    let list: Vec<PlaceDef> = vec![PlaceDef {
        object: Some("crate".into()),
        at: Some(PlaceAt::Named("click".into())),
        r#where: Some(toml::from_str("steps = [1, 2]").unwrap()),
        ..PlaceDef::default()
    }];
    let mut d = Vec::new();
    assert!(!check_place(
        "conditions.x",
        &list,
        PlaceOn::Condition,
        &mut d
    ));
    let text: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
    assert!(
        text.iter()
            .any(|t| t.starts_with("conditions.x.place[0].at: one of")),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|t| t.starts_with("conditions.x.place[0].where: is for [map] place")),
        "{text:?}"
    );
    let list = vec![PlaceDef {
        r#where: None,
        ..list[0].clone()
    }];
    let mut d = Vec::new();
    assert!(
        check_place("abilities.x", &list, PlaceOn::Ability, &mut d),
        "{d:?}"
    );

    // In a faction: image files from the mod, the aura's buff by its full name.
    let dir = mod_with(&["art/logs.png", "art/logs_dead.png"]);
    let toml = format!(
        "{HEADER}
[buffs.dug_in]
pin_resist = 30

[conditions.logs_line]
title = \"LOGS LINE\"
place = [
  {{ object = \"sandBags\", image = \"art/logs.png\", count = 6, at = \"front\", line = true }},
  {{ image = \"art/logs.png\", destroyed = \"art/logs_dead.png\", aura = {{ buff = \"dug_in\", radius = 120 }} }},
  {{ object = \"crate\", aura = {{ buff = {{ pin_resist = 10 }} }} }},
]

[abilities.wall]
name = \"WALL\"
place = [{{ object = \"sandBags\", at = \"click\" }}]
"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    let p = &f.conditions["logs_line"].place;
    assert_eq!(p.len(), 3);
    assert_eq!(p[0].image.as_deref(), Some("art/logs.png"));
    assert_eq!(p[1].destroyed.as_deref(), Some("art/logs_dead.png"));
    assert_eq!(
        p[1].aura.as_ref().unwrap().buff,
        BuffRef::Name("red_army:dug_in".into())
    );
    assert_eq!(
        p[2].aura.as_ref().unwrap().buff,
        BuffRef::Name("red_army:condition_logs_line_place2".into())
    );
    assert_eq!(
        f.abilities["wall"].place[0].at,
        Some(PlaceAt::Named("click".into()))
    );
    let json = serde_json::to_value(&f.conditions["logs_line"]).unwrap();
    assert_eq!(json["place"][0]["line"], true, "{json}");
    assert!(json["place"][0].get("where").is_none(), "{json}");

    let missing = format!(
        "{HEADER}
[conditions.x]
title = \"X\"
place = [{{ image = \"art/none.png\" }}, {{ object = \"crate\", aura = {{ buff = {{ wings = 1 }} }} }}]
"
    );
    let r = check_faction(&missing, dir.path());
    let e = errors(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("conditions.x.place[0].image") && m.contains("not found")),
        "{e:?}"
    );
    let wings: Vec<&String> = e.iter().filter(|m| m.contains("wings")).collect();
    assert_eq!(wings.len(), 1, "one error for the aura's bad buff: {e:?}");
}

#[test]
fn grunt_takes_every_unit_key() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/grunt/idle.png",
        "units/grunt/aim.png",
        "units/grunt_late/idle.png",
        "units/medic/idle.png",
    ]);
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[units.grunt]\nfolder = \"units/grunt\"\nframes = {{ fire = \"units/base/idle.png\" }}\nown_size = true\n\n[[units.grunt.variants]]\nid = \"late\"\nfolder = \"units/grunt_late\"\n\n[classes.medic]\nfolder = \"units/medic\"\nunits = [\"grunt\"]\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    assert_eq!(f.frames["grunt"]["idle"], "units/grunt/idle.png");
    assert_eq!(f.frames["grunt"]["fire"], "units/base/idle.png");
    assert!(f.own_size.contains("grunt_aim"), "{:?}", f.own_size);
    let ua = f.unit_art.iter().find(|u| u.unit == "grunt").unwrap();
    assert_eq!(
        (ua.tags.clone(), ua.variants[0].id.as_str()),
        (vec!["grunt".to_string()], "late")
    );
    assert_eq!(f.class_look_units["medic"], vec!["grunt"]);

    let r = check_faction(
        &format!(
            "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[units.grunt]\nkeep_game = true\n"
        ),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    assert!(
        !r.faction.unwrap().frames.contains_key("grunt"),
        "keep_game: the game's"
    );
}

#[test]
fn tank_crew_and_bailout_frames() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/crew/idle.png",
        "units/crew/bailout.png",
        "units/axis/bailout.png",
    ]);
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[units.tank_crew]\nfolder = \"units/crew\"\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.clone().unwrap();
    // tank_crew's own frames, the bailout frame among them; it doesn't wear base's.
    let tc = &f.frames["tank_crew"];
    assert_eq!(
        tc.keys().map(|s| s.as_str()).collect::<Vec<_>>(),
        vec!["bailout", "idle"]
    );
    assert!(
        f.frames.contains_key("grunt"),
        "grunt wears base: {:?}",
        f.frames.keys()
    );
    assert!(r
        .diagnostics
        .iter()
        .any(|d| d.message.contains("units.tank_crew:")
            && d.message.contains("drawn as the grunt's")));
    // Left out, tank_crew wears nothing of base's (its soldiers are drawn as the grunts).
    let toml = format!("{HEADER}[units.base]\nfolder = \"units/base\"\n");
    let f = check_faction(&toml, dir.path()).faction.unwrap();
    assert!(!f.frames.contains_key("tank_crew"));
    // The bailout frame by name too; any unit may have one.
    let toml = format!(
        "{HEADER}[units.base]\nframes = {{ bailout = \"units/axis/bailout.png\", idle = \"units/base/idle.png\" }}\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    assert!(r.faction.unwrap().frames["allied"].contains_key("bailout"));
    // tank_crew is a look, not a unit a soldier can be made as.
    let toml = format!(
        "{HEADER}[abilities.reinforce]\nname = \"R\"\nreinforce = {{ soldiers = [{{ unit = \"tank_crew\" }}] }}\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(
        errors(&r).iter().any(|m| m.contains("tank_crew")),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn unit_variants_and_class_looks() {
    let dir = mod_with(&[
        "units/base/idle.png",
        "units/desert/idle.png",
        "units/desert/dead.png",
        "units/desert/notes.png",
        "units/medic/idle.png",
        "units/sarge/idle.png",
    ]);
    let toml = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\nweight = 1\n\n[[units.base.variants]]\nid = \"desert\"\nweight = 3\nfolder = \"units/desert\"\nwhere = {{ steps = [5, 10] }}\n\n[units.sarge]\nfolder = \"units/sarge\"\nweight = 2\n\n[classes.medic]\nfolder = \"units/medic\"\n"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let w = warnings(&r);
    assert!(
        w.iter().any(|m| m.contains(
            "units.base.variants.desert: these files don't match a frame and are ignored: notes.png."
        )),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("units.sarge.weight: how often the unit comes as itself among its variants; it has none")),
        "{w:?}"
    );
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.message.contains("units.base.variants.desert: ")
                && d.message.contains("frames are the unit's own")),
        "{:?}",
        r.diagnostics
    );
    let f = r.faction.clone().unwrap();
    assert_eq!(f.unit_art.len(), 1);
    let ua = &f.unit_art[0];
    // The units left out that wear base's art wear its variants, grunt too.
    assert_eq!(ua.unit, "base");
    assert_eq!(ua.tags, vec!["allied", "para", "french", "grunt"]);
    assert_eq!(ua.weight, Some(1.0));
    let v = &ua.variants[0];
    assert_eq!((v.id.as_str(), v.weight), ("desert", 3.0));
    assert_eq!(
        v.frames.keys().map(|s| s.as_str()).collect::<Vec<_>>(),
        vec!["dead", "idle"]
    );
    assert_eq!(v.r#where.as_ref().and_then(|w| w.steps), Some([5, 10]));
    assert_eq!(
        f.class_looks
            .get("medic")
            .and_then(|l| l.get("idle"))
            .map(|s| s.as_str()),
        Some("units/medic/idle.png")
    );
    assert!(f.class_look_units.is_empty(), "no units: every unit");
    let json = serde_json::to_value(&f).unwrap();
    assert!(json["unit_art"][0]["variants"][0]["where"]["steps"].is_array());

    // A class look on some units: theirs and the units that wear their art.
    let toml = format!(
        "{HEADER}[units.base]
folder = \"units/base\"

[units.sarge]
folder = \"units/sarge\"

[classes.medic]
folder = \"units/medic\"
units = [\"base\", \"sarge\"]

[classes.gunner]
units = [\"base\"]
"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    assert!(
        warnings(&r)
            .iter()
            .any(|m| m.contains("classes.gunner.units: the units the class's look is drawn on; it has no folder or frames")),
        "{:?}",
        r.diagnostics
    );
    let f = r.faction.clone().unwrap();
    assert_eq!(
        f.class_look_units.get("medic"),
        Some(&vec![
            "allied".to_string(),
            "para".to_string(),
            "french".to_string(),
            "grunt".to_string(),
            "sarge".to_string()
        ])
    );
    let toml = format!(
        "{HEADER}[classes.medic]
folder = \"units/medic\"
units = [\"volks\"]

[classes.gunner]
folder = \"units/medic\"
units = []
"
    );
    let r = check_faction(&toml, dir.path());
    let e = errors(&r);
    assert!(
        e.iter()
            .any(|m| m.contains("classes.medic.units: \"volks\" is not a unit of this side")),
        "{e:?}"
    );
    assert!(
        e.iter()
            .any(|m| m.contains("classes.gunner.units: empty, so the look is drawn on nobody")),
        "{e:?}"
    );

    // Mistakes.
    let toml = format!(
        "{HEADER}[units.base]\nweight = -1\n\n[[units.base.variants]]\nid = \"a\"\n\n[units.para]\n\n[[units.para.variants]]\nid = \"bad id\"\n\n[[units.para.variants]]\nid = \"twice\"\n\n[[units.para.variants]]\nid = \"twice\"\n\n[[units.para.variants]]\nid = \"less\"\nweight = -2\n\n[[units.para.variants]]\nid = \"empty\"\n\n[classes.medic]\nframes = {{ flying = \"units/medic/idle.png\" }}\n"
    );
    let r = check_faction(&toml, dir.path());
    let e = errors(&r);
    for want in [
        "units.base.weight: no less than 0.",
        "units.para.variants.bad id.id: a name of letters, digits and _",
        "units.para.variants.twice: two variants of units.para have this id.",
        "units.para.variants.less.weight: no less than 0.",
        "classes.medic.frames: \"flying\" is not a frame a soldier has.",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    assert!(
        warnings(&r).iter().any(|m| m.contains(
            "units.para.variants.empty: no frames found, so it looks like the unit itself."
        )),
        "{:?}",
        r.diagnostics
    );
    // A unit section that only holds variants is no unit left without frames.
    assert!(
        !warnings(&r)
            .iter()
            .any(|m| m.contains("units.para: no frames found")),
        "{:?}",
        r.diagnostics
    );
}

/// `[sprites]` variants: a map object's and a building's checked, their files from the mod (a
/// missing one an error, its variant left out), where resolved; wrong ones reported.
#[test]
fn sprite_variants_are_checked() {
    let dir = mod_with(&[
        "art/sedan.png",
        "art/sedan_burnt.png",
        "art/van.png",
        "art/floor.png",
    ]);
    let toml = format!(
        "{HEADER}
[sprites]
car = {{ weight = 2, variants = [
  {{ file = \"art/sedan.png\", destroyed = \"art/sedan_burnt.png\" }},
  {{ file = \"art/van.png\", weight = 3, where = {{ steps = [10, 30] }} }},
  {{ file = \"art/gone.png\" }},
] }}
germanBuilding = {{ variants = [{{ floor = \"art/floor.png\" }}] }}
"
    );
    let r = check_faction(&toml, dir.path());
    let text: Vec<&str> = r.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(
        text.iter()
            .any(|t| t.contains("sprites.car.variants[2].file: file \"art/gone.png\" not found")),
        "{text:?}"
    );
    assert!(
        !text.iter().any(|t| t.contains("germanBuilding")),
        "a building's base name is known: {text:?}"
    );
    let r = check_faction(
        &toml
            .replace(
                "  {{ file = \"art/gone.png\" }},
",
                "",
            )
            .replace(
                "  { file = \"art/gone.png\" },
",
                "",
            ),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    let f = r.faction.unwrap();
    let car = &f.sprite_variants["car"];
    assert_eq!(car.weight, Some(2.0));
    assert_eq!(car.list.len(), 2);
    assert_eq!(car.list[0].file.as_deref(), Some("art/sedan.png"));
    assert_eq!(
        car.list[0].destroyed.as_deref(),
        Some("art/sedan_burnt.png")
    );
    assert_eq!(car.list[0].weight, 1.0);
    assert_eq!(car.list[1].weight, 3.0);
    assert_eq!(car.list[1].r#where.as_ref().unwrap().steps, Some([10, 30]));
    assert!(!f.sprites.contains_key("car"), "the game's car stays");
    let b = &f.sprite_variants["germanBuilding"];
    assert_eq!(b.list[0].floor.as_deref(), Some("art/floor.png"));
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(
        json["sprite_variants"]["car"]["list"][1]["where"]["steps"][0],
        10
    );

    // Wrong ones.
    let mut d = Vec::new();
    let v = |s: &str| -> Vec<SpriteVariant> { toml::from_str::<SV>(s).unwrap().v };
    #[derive(serde::Deserialize)]
    struct SV {
        v: Vec<SpriteVariant>,
    }
    assert!(!check_sprite_variants(
        "sprites.germanBuilding",
        "germanBuilding",
        &v("v = [{ file = \"a.png\" }, { destroyed = \"b.png\" }]"),
        None,
        &mut d
    ));
    assert!(!check_sprite_variants(
        "sprites.car",
        "car",
        &v("v = [{ floor = \"a.png\" }, { file = \"a.png\", weight = -1, where = { steps = [5, 1] } }]"),
        Some(-1.0),
        &mut d
    ));
    assert!(!check_sprite_variants(
        "sprites.crate1",
        "crate1",
        &[],
        Some(1.0),
        &mut d
    ));
    let text: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
    for want in [
        "sprites.germanBuilding.variants[0]: germanBuilding is a building",
        "sprites.germanBuilding.variants[1]: needs floor or roof",
        "sprites.car.weight: a number, 0 or more.",
        "sprites.car.variants[0]: floor and roof are a building's",
        "sprites.car.variants[0]: needs a file.",
        "sprites.car.variants[1].weight: a number, 0 or more.",
        "sprites.car.variants[1].where.steps:",
        "sprites.crate1.weight: the game's image's chance against variants",
    ] {
        assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
    }
    assert!(
        is_building_image("church")
            && !is_building_image("car")
            && !is_building_image("church_floor")
    );
}

#[test]
fn objectives_are_checked_per_kind() {
    let check = |src: &str| {
        let q: BTreeMap<String, ConditionDef> = toml::from_str(src).unwrap();
        check_conditions(&q)
    };
    let errs = |d: &[ManifestDiagnostic]| -> Vec<String> {
        d.iter()
            .filter(|x| x.severity == DiagnosticSeverity::Error)
            .map(|x| x.message.clone())
            .collect()
    };
    let warns = |d: &[ManifestDiagnostic]| -> Vec<String> {
        d.iter()
            .filter(|x| x.severity == DiagnosticSeverity::Warning)
            .map(|x| x.message.clone())
            .collect()
    };
    // Each kind complete: no errors.
    let ok = check(
        r#"[a]
title = "A"
objective = { kind = "reach", target = "enemy", minutes = 5 }
[b]
title = "B"
objective = { kind = "hold", target = { object = "sandBags", at = "front" }, seconds = 120, radius = 200 }
[c]
title = "C"
objective = { kind = "destroy", target = { object = "mediumGermanBuilding", at = [1500, 400] } }
[d]
title = "D"
objective = { kind = "timer", minutes = 20, reward = 2, fail = 0 }
[e]
title = "E"
objective = { kind = "carry", from = "start" }
[f]
title = "F"
objective = { kind = "escort", from = "front", target = "start", name = "the wounded", unit = "base" }
[g]
title = "G"
objective = { kind = "escort", vehicle = "deuce", target = [2000, 300] }
[h]
title = "H"
objective = { kind = "clear", target = [900, 300], seconds = 10, text = "Clear it", met_text = "Clear", failed_text = "Not clear" }
"#,
    );
    assert!(errs(&ok).is_empty(), "{ok:?}");
    assert!(warns(&ok).is_empty(), "{ok:?}");
    // What each kind needs.
    let bad = check(
        r#"[a]
title = "A"
objective = { kind = "reach" }
[b]
title = "B"
objective = { kind = "hold", target = "front" }
[c]
title = "C"
objective = { kind = "destroy", target = "enemy" }
[d]
title = "D"
objective = { kind = "timer" }
[e]
title = "E"
objective = { kind = "clear", target = "front" }
[f]
title = "F"
objective = { kind = "destroy", target = { object = "trench" } }
[g]
title = "G"
objective = { kind = "escort", target = "start", unit = "base", vehicle = "deuce" }
[h]
title = "H"
objective = { kind = "escort", target = "start", vehicle = "tiger" }
[i]
title = "I"
objective = { kind = "escort", target = "start", unit = "no_such_unit" }
[j]
title = "J"
objective = { kind = "dance" }
[k]
title = "K"
objective = { kind = "reach", target = "click", radius = 0, minutes = -1, reward = -2 }
[l]
title = "L"
objective = { kind = "reach", target = { object = "car", count = 2, at = "squad" }, text = "" }
"#,
    );
    let e = errs(&bad);
    for want in [
        "conditions.a.objective.target: reach needs a target",
        "conditions.b.objective.seconds: hold needs the seconds the spot is held, in all",
        "conditions.c.objective.target: destroy needs an object to destroy",
        "conditions.d.objective.minutes: a timer needs the minutes",
        "conditions.e.objective.seconds: clear needs the seconds the spot is kept clear",
        "conditions.f.objective.target.object: a trench",
        "conditions.g.objective: an escort is a soldier (unit) or a vehicle, not both",
        "conditions.h.objective.vehicle: \"tiger\" is an Axis vehicle",
        "conditions.i.objective.unit: \"no_such_unit\" is not one of the player's side's units",
        "conditions.j.objective.kind: one of reach, hold, destroy, timer, carry, escort, clear",
        "conditions.k.objective.target: one of start, front, enemy, anywhere, line, or [x, y]",
        "conditions.k.objective.radius: more than 0",
        "conditions.k.objective.minutes: more than 0",
        "conditions.k.objective.reward: the battle's XP is multiplied by it",
        "conditions.l.objective.target.count: a target is one object",
        "conditions.l.objective.target.at: one of start, front, enemy, anywhere, line",
        "conditions.l.objective.text: empty",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    // Keys another kind takes are left out, with a warning.
    let w = warns(&check(
        r#"[a]
title = "A"
objective = { kind = "timer", minutes = 5, target = "enemy", seconds = 3, from = "start", unit = "base" }
"#,
    ));
    for want in [
        "a timer is the battle won in time; the target is left out",
        "seconds: is for hold and clear",
        "from: is where carry's crate lies",
        "unit: is for escort",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
    // A faction's target image is its own file.
    let dir = mod_with(&["props/workshop.png"]);
    let src = format!(
        "{HEADER}
[conditions.workshop]
title = \"WORKSHOP\"
objective = {{ kind = \"destroy\", target = {{ object = \"car\", image = \"props/workshop.png\", destroyed = \"props/gone.png\" }} }}
"
    );
    let e = errors(&check_faction(&src, dir.path()));
    assert!(
        e.iter().any(|m| m.contains(
            "conditions.workshop.objective.target.destroyed: file \"props/gone.png\" not found"
        )),
        "{e:?}"
    );
}

#[test]
fn wave_tables_are_checked() {
    let check = |src: &str| {
        #[derive(serde::Deserialize)]
        struct Q {
            waves: Vec<WaveDef>,
        }
        let q: Q = toml::from_str(src).unwrap();
        check_waves(&q.waves)
    };
    let errs = |d: &[ManifestDiagnostic]| -> Vec<String> {
        d.iter()
            .filter(|x| x.severity == DiagnosticSeverity::Error)
            .map(|x| x.message.clone())
            .collect()
    };
    let warns = |d: &[ManifestDiagnostic]| -> Vec<String> {
        d.iter()
            .filter(|x| x.severity == DiagnosticSeverity::Warning)
            .map(|x| x.message.clone())
            .collect()
    };
    let ok = check(
        r#"[[waves]]
wave = [10, 30]
units = [{ unit = "ss", count = [2, 4] }, { unit = "fj", count = 2, class = "gunner" }]
[[waves]]
wave = 40
vehicles = [{ tag = "tiger" }]
chance = 25
[[waves]]
where = { sectors = ["hurtgen_forest"] }
mode = "replace"
units = [{ unit = "jager", count = [16, 20] }, { unit = "base", class = "sniper", weapon = "g43" }, { unit = "crew" }, { unit = "frie" }]
"#,
    );
    assert!(errs(&ok).is_empty() && warns(&ok).is_empty(), "{ok:?}");
    let placed = check(
        "[[waves]]\nwave = 40\nvehicles = [{ tag = \"tiger\" }, { tag = \"r35\" }, { tag = \"armoredCannon\" }]\n",
    );
    assert_eq!(warns(&placed).len(), 2, "{placed:?}");
    assert!(warns(&placed)[0].starts_with("waves[0].vehicles[1].tag: \"r35\" needs a place"));
    let bad = check(
        r#"[[waves]]
wave = 0
units = [{ unit = "para" }, { unit = "ss", count = 0 }, { unit = "fj", class = "medic" }, { unit = "vg", count = [3, 2] }]
vehicles = [{ tag = "sherman" }, { tag = "zeppelin" }]
mode = "instead"
chance = 120
[[waves]]
wave = [5, 2]
where = { sectors = [40] }
units = [{ unit = "base", weapon = "phaser" }]
[[waves]]
mode = "replace"
"#,
    );
    let e = errs(&bad).join("\n");
    for want in [
        "waves[0].wave: a wave's number",
        "waves[0].units[0].unit: \"para\" is not one of the enemy's units",
        "waves[0].units[1].count",
        "waves[0].units[2].class: one of gunner, sniper",
        "waves[0].units[3].count",
        "waves[0].vehicles[0].tag: \"sherman\" is the player's side's",
        "waves[0].vehicles[1].tag: \"zeppelin\" is not a vehicle the game spawns",
        "waves[0].mode: add",
        "waves[0].chance: from 0 to 100",
        "waves[1].wave",
        "waves[1].where.sectors: 40 is not a Campaign sector",
    ] {
        assert!(e.contains(want), "{want}: {e}");
    }
    let w = warns(&bad).join("\n");
    assert!(
        w.contains("waves[1].units[0].weapon: \"phaser\" is not one of the game's weapons"),
        "{w}"
    );
    assert!(w.contains("waves[2]: has no units and no vehicles"), "{w}");
    let vehicles_only = check(
        r#"[[waves]]
where = { sectors = ["hurtgen_forest"] }
mode = "replace"
vehicles = [{ tag = "tiger" }]
[[waves]]
wave = 40
mode = "replace"
vehicles = [{ tag = "tiger" }]
"#,
    );
    let w = warns(&vehicles_only);
    assert!(errs(&vehicles_only).is_empty(), "{vehicles_only:?}");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].starts_with("waves[0]: replace with only vehicles"),
        "{w:?}"
    );
    assert!(resolve_waves_ok(
        "[[waves]]\nunits = [{ unit = \"luft\", count = 150 }]\n"
    ));
}

#[test]
fn waves_take_the_factions_own_weapons() {
    let dir = mod_with(&["weapons/svd_top.png", "weapons/svd_side.png"]);
    let src = "schema = 1
id = \"example_army\"
name = \"Example Army\"
replaces = \"axis\"

[[weapons]]
tag = \"svd\"
based_on = \"scopedG43\"
name = \"SVD\"
top_sprite = \"weapons/svd_top.png\"
side_sprite = \"weapons/svd_side.png\"
loot_side = \"axis\"

[[waves]]
units = [{ unit = \"base\", count = 2, class = \"sniper\", weapon = \"svd\" }, { unit = \"base\", count = 1, weapon = \"phaser\" }]
";
    let w = warnings(&check_faction(src, dir.path()));
    assert!(
        !w.iter()
            .any(|m| m.contains("\"svd\" is not one of the game's weapons")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|m| m.contains("\"phaser\" is not one of the game's weapons")),
        "{w:?}"
    );
}

fn resolve_waves_ok(src: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Q {
        waves: Vec<WaveDef>,
    }
    let q: Q = toml::from_str(src).unwrap();
    let mut d = Vec::new();
    let r = waves::resolve_waves("waves", &q.waves, None, &mut d);
    r.is_some_and(|r| r[0].units[0].count == [150, 150])
        && d.iter()
            .any(|x| x.message.contains("more than 100 at once"))
}

#[test]
fn drones_are_checked() {
    let dir = mod_with(&["d.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"vog\"
sprite = \"d.png\"
impact = true

[[ordnance]]
id = \"lancet\"
kind = \"loiter\"
sprite = \"d.png\"
loiter = 30
radius = 200
speed = 200
health = 2
shot_chance = 1
shots = 2
guided = {{ targets = \"both\" }}

[[ordnance]]
id = \"mavic\"
kind = \"loiter\"
sprite = \"d.png\"
drops = {{ id = \"vog\", count = 4, every = 3 }}

[[ordnance]]
id = \"borrowed\"
kind = \"loiter\"
sprite = \"d.png\"
drops = {{ id = \"other_mod:vog\" }}

[abilities.lancet]
name = \"Lancet\"
ordnance = \"lancet\"

[conditions.drones_overhead]
title = \"DRONES OVERHEAD\"
ordnance = [{{ id = \"mavic\", every = 60, by = \"axis\", at = \"squad\" }}]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let l = &f.ordnance[1];
    assert_eq!((l.speed, l.shots), (Some(200.0), Some(2)));
    let d = l.drone.clone().unwrap();
    assert_eq!(
        (d.loiter, d.radius, d.health, d.shot_chance),
        (Some(30.0), Some(200.0), Some(2), Some(1.0))
    );
    assert_eq!(l.guided.clone().unwrap().targets, "both");
    let m = f.ordnance[2].drone.clone().unwrap().drops.unwrap();
    assert_eq!((m.id.as_str(), m.count, m.every), ("red_army:vog", 4, 3.0));
    assert_eq!(
        f.ordnance[3].drone.clone().unwrap().drops.unwrap().id,
        "other_mod:vog"
    );

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"shell\"
kind = \"artillery\"

[[ordnance]]
id = \"a\"
kind = \"loiter\"
loiter = 0
radius = 5
health = 1.5
shot_chance = 101

[[ordnance]]
id = \"b\"
kind = \"loiter\"
sprite = \"d.png\"
drops = {{ id = \"shell\", count = 0, every = 0 }}

[[ordnance]]
id = \"c\"
kind = \"loiter\"
sprite = \"d.png\"
drops = {{ id = \"nothing\" }}
loiter = 10
guided = true
explosion = \"frag\"
spread = 50

[[ordnance]]
id = \"d\"
sprite = \"d.png\"
radius = 100
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "a drone needs a sprite",
        "drops: \"shell\" is a artillery ordnance",
        "drops.count",
        "drops.every",
        "there is no [[ordnance]] \"nothing\"",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let w = warnings(&r);
    for want in [
        "loiter is left out",
        "guided is how a drone dives",
        "has no warhead",
        "a drone circles the spot",
        "are for a drone (kind = \"loiter\")",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
    // The numbers, on a drone with a sprite.
    let nums = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
kind = \"loiter\"
sprite = \"d.png\"
loiter = 0
radius = 5
health = 1.5
shot_chance = 101
"
    );
    let e = errors(&check_faction(&nums, dir.path()));
    for want in ["loiter", ".radius", ".health", ".shot_chance"] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}

#[test]
fn abilities_and_conditions_fire_guided_rounds() {
    let dir = mod_with(&["atgm.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"hellfire\"
kind = \"rifle\"
sprite = \"atgm.png\"
guided = {{ top_attack = true }}

[abilities.overwatch]
name = \"Overwatch\"
ordnance = \"hellfire\"

[conditions.drone_cover]
title = \"DRONE COVER\"
ordnance = [{{ id = \"hellfire\", every = 90, at = \"enemy\" }}]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    assert_eq!(
        f.abilities["overwatch"].ordnance.as_deref(),
        Some("red_army:hellfire")
    );

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"plain\"
kind = \"rifle\"
sprite = \"atgm.png\"

[abilities.a]
name = \"A\"
ordnance = \"plain\"

[conditions.b]
title = \"B\"
ordnance = [{{ id = \"plain\" }}]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in ["abilities.a.ordnance", "conditions.b.ordnance[0]"] {
        assert!(
            e.iter()
                .any(|m| m.contains(want) && m.contains("guided round")),
            "{want}: {e:?}"
        );
    }
}

#[test]
fn guided_ordnance_is_checked() {
    let dir = mod_with(&["atgm.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"atgm\"
kind = \"rifle\"
sprite = \"atgm.png\"
guided = {{ turn_rate = 90, seek = 300, targets = \"vehicles\", top_attack = true }}

[[ordnance]]
id = \"seeker\"
sprite = \"atgm.png\"
guided = true

[[ordnance]]
id = \"off\"
sprite = \"atgm.png\"
guided = false
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    let g = f.ordnance[0].guided.clone().unwrap();
    assert_eq!(
        (g.turn_rate, g.seek, g.targets.as_str(), g.top_attack),
        (90.0, 300.0, "vehicles", true)
    );
    let d = f.ordnance[1].guided.clone().unwrap();
    assert_eq!(
        (d.turn_rate, d.seek, d.targets.as_str(), d.top_attack),
        (120.0, 250.0, "vehicles", false)
    );
    assert!(f.ordnance[2].guided.is_none());

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"atgm\"
sprite = \"atgm.png\"
guided = {{ turn_rate = 0, seek = -5, targets = \"planes\" }}

[[ordnance]]
id = \"men\"
sprite = \"atgm.png\"
guided = {{ targets = \"soldiers\", top_attack = true }}

[[ordnance]]
id = \"barrage\"
kind = \"artillery\"
guided = true
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in ["guided.turn_rate", "guided.seek", "guided.targets"] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let w = warnings(&r);
    for want in [
        "top_attack changes only",
        "guided is for a thrown or rifle grenade",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
    let unknown = format!(
        "{HEADER}
[[ordnance]]
id = \"atgm\"
sprite = \"atgm.png\"
guided = {{ homing = true }}
"
    );
    assert!(
        !errors(&check_faction(&unknown, dir.path())).is_empty(),
        "an unknown key"
    );
}

#[test]
fn vehicle_overlays_are_checked() {
    let dir = mod_with(&["o.png"]);
    let ok = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
overlays = [
  {{ file = \"o.png\", follows = \"target\", offset = [-28, -40], pivot = [0, -8], range = 500, turn_rate = 90 }},
  {{ file = \"o.png\", when = \"firing\", gun = \"coax\", flash = 0.2, layer = \"top\", size = [16, 20] }},
  {{ file = \"o.png\", spin = -45, follows = \"turret\", layer = \"above_turret\" }},
]

[[vehicle_variants]]
of = \"sherman\"
id = \"bare\"
overlays = []
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let o = f.vehicles[0].overlays.clone().unwrap();
    assert_eq!(o.len(), 3);
    assert_eq!(
        (o[0].range, o[1].flash, o[2].spin),
        (Some(500.0), Some(0.2), Some(-45.0))
    );
    assert_eq!(f.vehicle_variants[0].overlays, Some(Vec::new()));

    let bad = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
overlays = [
  {{ file = \"o.txt\" }},
  {{ file = \"missing.png\" }},
  {{ file = \"o.png\", follows = \"wheels\", layer = \"under\", when = \"never\", gun = \"rockets\" }},
  {{ file = \"o.png\", size = [0, 10], flash = 0, range = -1, turn_rate = 0 }},
  {{ file = \"o.png\", range = 100, flash = 0.5 }},
]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "overlays[0].file: \"o.txt\" is not an image file",
        "overlays[1].file",
        "follows: \"wheels\" is not one of body, turret, target",
        "layer: \"under\"",
        "when: \"never\"",
        "gun: \"rockets\"",
        "overlays[3].size",
        "overlays[3].flash",
        "overlays[3].range",
        "overlays[3].turn_rate",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let w = warnings(&r);
    for want in [
        "overlays[4]: range and turn_rate are for follows = \"target\"",
        "overlays[4]: flash and gun are for when = \"firing\"",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }

    // qm.toml: the same checks, on any vehicle or group.
    let table: BTreeMap<String, VehicleTweak> = toml::from_str(
        "[allied]\noverlays = [{ file = \"x.png\", layer = \"middle\" }]\n[jeep]\noverlays = []\n",
    )
    .unwrap();
    let (_, diags) = check_vehicles(&table);
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("vehicles.allied.overlays[0].layer")),
        "{diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|d| d.message.contains("vehicles.jeep: sets nothing")),
        "{diags:?}"
    );
}

/// A vehicle's turrets: a tree in any order comes out parents first, a gun's fires under the
/// faction's id; bad ids, parents, loops, keys and numbers are errors; keys a turret does not
/// use, and one that does nothing, are warnings; qm.toml checks the same.
#[test]
fn vehicle_turrets_are_checked() {
    let dir = mod_with(&["o.png", "r.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"rocket\"
sprite = \"r.png\"

[[vehicles]]
reskin = \"sherman\"
turrets = [
  {{ id = \"cmdr_mg\", parent = \"cmdr\", file = \"o.png\", offset = [0, 6], gun = {{ damage = 200, burst = [3, 6], sound = \"fifty\" }} }},
  {{ id = \"cmdr\", parent = \"turret\", file = \"o.png\", offset = [-20, -10], aims = \"target\", arc = [-120, 120], turn_rate = 90 }},
  {{ id = \"cmdr_crew\", parent = \"cmdr\", file = \"o.png\", when = \"manned\" }},
  {{ id = \"bow\", file = \"o.png\", offset = [10, 60], aims = \"target\", arc = [-30, 30], targets = \"soldiers\", gun = {{ ammo = 400 }} }},
  {{ id = \"pod\", parent = \"turret\", offset = [12, 0], gun = {{ fires = \"rocket\", reload = 6 }} }},
]

[[vehicle_variants]]
of = \"sherman\"
id = \"bare\"
turrets = []
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let t = f.vehicles[0].turrets.clone().unwrap();
    let ids: Vec<&str> = t.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["cmdr", "cmdr_crew", "bow", "pod", "cmdr_mg"]);
    assert_eq!(t[1].when.as_deref(), Some("manned"));
    assert_eq!(
        t[3].gun.as_ref().unwrap().fires.as_deref(),
        Some("red_army:rocket")
    );
    assert_eq!(f.vehicle_variants[0].turrets, Some(Vec::new()));

    let bad = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
turrets = [
  {{ id = \"body\" }},
  {{ id = \"a b\" }},
  {{ id = \"x\", file = \"x.txt\" }},
  {{ id = \"x\", aims = \"wheels\", targets = \"birds\", layer = \"under\", when = \"sometimes\" }},
  {{ id = \"y\", parent = \"nowhere\" }},
  {{ id = \"p\", parent = \"q\" }},
  {{ id = \"q\", parent = \"p\" }},
  {{ id = \"n\", aims = \"target\", size = [0, 1], turn_rate = 0, range = -1, arc = [30, -30] }},
  {{ id = \"g\", gun = {{ fires = \" \", burst = [3, 2], ammo = 0, damage = 0, interval = 0, reload = -1, cone = 200, muzzle = [1, nan], sound = \"\" }} }},
  {{ id = \"w\", file = \"o.png\", arc = [-10, 10], turn_rate = 30, range = 100, gun = {{ fires = \"rocket\", damage = 50 }} }},
  {{ id = \"idle\" }},
  {{ id = \"gone\", file = \"missing.png\" }},
]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "turrets[0].id: \"body\" names the vehicle's own body or turret",
        "turrets[1].id: \"a b\" is letters, digits, _ and - only",
        "turrets[2].file: \"x.txt\" is not an image file",
        "turrets[3].id: \"x\" is used by another turret",
        "aims: \"wheels\" is not one of parent, target",
        "targets: \"birds\"",
        "layer: \"under\"",
        "when: \"sometimes\" is not one of always, manned, unmanned",
        "turrets[4].parent: \"nowhere\" is not body, turret or one of its turrets' ids",
        "turrets[5].parent: \"q\" sits on it",
        "turrets[7].size",
        "turrets[7].turn_rate",
        "turrets[7].range",
        "turrets[7].arc",
        "turrets[8].gun.fires",
        "turrets[8].gun.burst",
        "turrets[8].gun.ammo",
        "turrets[8].gun.damage",
        "turrets[8].gun.interval",
        "turrets[8].gun.reload",
        "turrets[8].gun.cone",
        "turrets[8].gun.muzzle",
        "turrets[8].gun.sound",
        "turrets[11].file",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let w = warnings(&r);
    for want in [
        "turrets[9]: arc and turn_rate are for aims = \"target\"",
        "turrets[9].gun.damage: is a machine gun's",
        "turrets[9].gun.fires: \"rocket\" is not an [[ordnance]] id of this faction",
        "turrets[10] (idle): no file, no gun and no turret on it",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }

    // qm.toml: the same checks, on any vehicle or group.
    let table: BTreeMap<String, VehicleTweak> = toml::from_str(
        "[allied]\nturrets = [{ id = \"t\", parent = \"hull\" }]\n[jeep]\nturrets = []\n",
    )
    .unwrap();
    let (_, diags) = check_vehicles(&table);
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("vehicles.allied.turrets[0].parent")),
        "{diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|d| d.message.contains("vehicles.jeep: sets nothing")),
        "{diags:?}"
    );
}

/// A vehicle's fires and muzzle: the faction's own round under its id, a muzzle that is not
/// [x, y] numbers, a muzzle without fires, and qm.toml's on a group or "" for the game's gun.
#[test]
fn turrets_the_game_never_draws_are_warned() {
    let dir = mod_with(&["v/gun.png", "v/body.png"]);
    let toml = format!(
        "{HEADER}
[sprites]
pak38Turret = \"v/gun.png\"
shermanTurret = \"v/gun.png\"

[[vehicles]]
reskin = \"m5\"
body = \"v/body.png\"
turret = \"v/gun.png\"

[[vehicles]]
reskin = \"sherman\"
turret = \"v/gun.png\"

[[vehicle_variants]]
of = \"ambulance\"
id = \"red_cross\"
parts = {{ Turret = \"v/gun.png\" }}

[conditions.fog]
title = \"FOG\"
sprites = {{ stugTurret = \"v/gun.png\" }}
"
    );
    let r = check_faction(&toml, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    let has = |s: &str| w.iter().any(|m| m.contains(s));
    assert!(
        has("vehicles[0] (m5): m5 has no turret in the game, so m5Turret never shows. Draw the gun into the body"),
        "{w:?}"
    );
    assert!(has("vehicle_variants[0] (red_cross): ambulance has no turret in the game, so ambulanceTurret never shows"), "{w:?}");
    assert!(
        has("sprites.pak38Turret: pak38 has no turret in the game"),
        "{w:?}"
    );
    assert!(
        has("conditions.fog.sprites.stugTurret: stug has no turret in the game"),
        "{w:?}"
    );
    assert!(!has("sherman"), "{w:?}");
    // Warned, not left out.
    let f = r.faction.unwrap();
    assert!(f.vehicles[0].parts.contains_key("m5Turret"));
    assert!(f.sprites.contains_key("pak38Turret"));
    assert_eq!(vanilla::undrawn_turret("pak36bTurret"), Some("pak36b"));
    assert_eq!(vanilla::undrawn_turret("pak88Turret"), None);
    assert_eq!(vanilla::undrawn_turret("m5Body"), None);
}

#[test]
fn vehicle_fires_are_checked() {
    let dir = mod_with(&["j.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"javelin\"
sprite = \"j.png\"

[[vehicles]]
reskin = \"sherman\"
fires = \"javelin\"
muzzle = [0, 40]

[[vehicle_variants]]
of = \"sherman\"
id = \"plain\"
fires = \"\"
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    assert_eq!(f.vehicles[0].fires.as_deref(), Some("red_army:javelin"));
    assert_eq!(f.vehicles[0].muzzle, Some([0.0, 40.0]));
    assert_eq!(f.vehicle_variants[0].fires.as_deref(), Some(""));

    let bad = format!(
        "{HEADER}
[[vehicles]]
reskin = \"sherman\"
fires = \"unknown\"
muzzle = [nan, 0]

[[vehicles]]
reskin = \"stuart\"
muzzle = [0, 10]
"
    );
    let r = check_faction(&bad, dir.path());
    assert!(
        errors(&r)
            .iter()
            .any(|m| m.contains("vehicles[0] (sherman).muzzle: [x, y]")),
        "{:?}",
        errors(&r)
    );
    let w = warnings(&r);
    for want in [
        "vehicles[0] (sherman).fires: \"unknown\" is not an [[ordnance]] id of this faction",
        "vehicles[1] (stuart).muzzle: it is where fires leaves the gun",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }

    let table: BTreeMap<String, VehicleTweak> =
        toml::from_str("[allied]\nfires = \"tow\"\nmuzzle = [0, 30]\n[jeep]\nfires = \"\"\n[kubel]\nmuzzle = [1, 2]\n")
            .unwrap();
    let (_, diags) = check_vehicles(&table);
    let msgs: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("vehicles.kubel.muzzle: it is where fires leaves the gun")),
        "{msgs:?}"
    );
    assert!(
        !msgs
            .iter()
            .any(|m| m.contains("vehicles.allied") || m.contains("vehicles.jeep")),
        "{msgs:?}"
    );
}

#[test]
fn aircraft_are_checked() {
    let dir = mod_with(&["h.png", "rotor.png", "wreck.png"]);
    let ok = format!(
        "{HEADER}
[[ordnance]]
id = \"blackhawk\"
kind = \"lands\"
sprite = \"h.png\"
size = [60, 90]
speed = 220
hover = 6
health = 8
shot_chance = 1
soldiers = [{{ unit = \"para\", class = \"medic\", count = 2 }}, {{ count = 4 }}]
contents = [\"loot_medPack\"]
shots = 4
heal = {{ amount = 60, radius = 250 }}
wreck = \"wreck.png\"
overlays = [{{ file = \"rotor.png\", size = [90, 90], spin = 900 }}]

[[ordnance]]
id = \"chinook\"
kind = \"lands\"
sprite = \"h.png\"
land = true
cargo = 3

[abilities.air_ambulance]
name = \"Air ambulance\"
ordnance = \"blackhawk\"

[conditions.air_assault]
title = \"AIR ASSAULT\"
ordnance = [{{ id = \"chinook\", every = 120, at = \"squad\" }}]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    let f = r.faction.unwrap();
    let b = &f.ordnance[0];
    assert_eq!(
        (b.kind.as_str(), b.speed, b.shots),
        ("lands", Some(220.0), Some(4))
    );
    assert_eq!(b.explosion, "bombExplosion");
    let a = b.aircraft.clone().unwrap();
    assert_eq!(
        (a.hover, a.health, a.shot_chance, a.size),
        (Some(6.0), Some(8), Some(1.0), Some([60.0, 90.0]))
    );
    assert_eq!(a.soldiers.len(), 2);
    assert_eq!(a.heal.clone().unwrap().radius, Some(250.0));
    assert!(a.wreck.unwrap().ends_with("wreck.png"));
    assert_eq!(a.overlays.len(), 1);
    assert_eq!(a.overlays[0].spin, Some(900.0));
    let c = f.ordnance[1].aircraft.clone().unwrap();
    assert!(c.land && c.cargo == Some(3));
    // What the game is handed: the aircraft's keys at the top of the entry.
    let json = serde_json::to_value(b).unwrap();
    assert_eq!(json["hover"], 6.0);
    assert_eq!(json["soldiers"][0]["unit"], "para");

    let bad = format!(
        "{HEADER}
[[ordnance]]
id = \"a\"
kind = \"lands\"
soldiers = [{{ count = 1 }}]

[[ordnance]]
id = \"b\"
kind = \"lands\"
sprite = \"h.png\"
hover = 700
health = 0
shot_chance = 200
cargo = 20
size = [0, 10]
soldiers = [{{ unit = \"ss\", class = \"pilot\", count = 30 }}, {{ count = 20 }}]
heal = {{ amount = \"some\", at = \"all\" }}
wreck = \"missing.png\"

[[ordnance]]
id = \"c\"
kind = \"lands\"
sprite = \"h.png\"
spread = 50
loiter = 5
overlays = [{{ file = \"rotor.png\", follows = \"target\" }}]

[[ordnance]]
id = \"d\"
kind = \"artillery\"
hover = 5
land = true
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "an aircraft needs a sprite",
        ".hover",
        ".health",
        ".shot_chance",
        ".cargo",
        ".size",
        "soldiers[1].count",
        "\"ss\" is a unit of the Germans",
        "\"pilot\" is not a class",
        "50 soldiers",
        "heal.amount",
        "missing.png",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    let w = warnings(&r);
    for want in [
        "heal.at",
        "an aircraft comes down on the spot",
        "loiter, radius and drops are for a drone",
        "carries nothing",
        "are for a vehicle's overlay",
        "are for an aircraft (kind = \"lands\")",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
}

#[test]
fn civilians_are_checked() {
    let dir = mod_with(&[
        "civ/man/idle.png",
        "civ/man/pinned.png",
        "civ/man/scared.png",
        "civ/man/dead.png",
        "civ/man/deadBBQ.png",
        "civ/woman/idle.png",
        "x/dead_w.png",
    ]);
    let ok = format!(
        "{HEADER}
[[civilians]]
count = [4, 8]
where = {{ sectors = [\"aachen\"] }}
penalty = {{ xp = 10 }}
hidden = {{ unit = \"volks\", class = \"gunner\", chance = 10 }}
looks = [
  {{ id = \"man\", folder = \"civ/man\", weight = 2 }},
  {{ id = \"woman\", folder = \"civ/woman\", frames = {{ dead = \"x/dead_w.png\" }} }},
]
"
    );
    let r = check_faction(&ok, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    assert!(
        w.len() == 1
            && w.iter()
                .any(|m| m
                    .contains("looks[1]: has no scared frame; it is drawn with its idle frame")),
        "{w:?}"
    );
    let f = r.faction.unwrap();
    let c = &f.civilians[0];
    assert_eq!(c.count, [4, 8]);
    assert_eq!(c.spawn, "houses");
    assert_eq!(c.scale, 1.0);
    assert_eq!(c.penalty_xp, Some(10));
    assert_eq!(c.looks[0].files["pinned"], "civ/man/pinned.png");
    assert_eq!(c.looks[0].files["deadBBQ"], "civ/man/deadBBQ.png");
    assert!(!c.looks[0].files.contains_key("buringMan1"));
    assert_eq!(c.looks[1].files["dead"], "x/dead_w.png");
    let h = c.hidden.clone().unwrap();
    assert_eq!((h.unit.as_str(), h.chance, h.range), ("volks", 10.0, 250.0));
    assert!(c.r#where.is_some());
    let json = serde_json::to_value(c).unwrap();
    assert_eq!(json["looks"][0]["files"]["idle"], "civ/man/idle.png");

    let bad = format!(
        "{HEADER}
[[civilians]]
count = 0
spawn = \"street\"
stray = 120
hidden = {{ unit = \"marine\", chance = 5 }}
looks = [
  {{ id = \"a\", folder = \"nothing\" }},
  {{ id = \"b\", frames = {{ pinned = \"civ/man/pinned.png\" }} }},
  {{ id = \"b\", frames = {{ walk = \"civ/man/idle.png\", idle = \"gone.png\" }} }},
  {{ id = \"c\" }},
]
"
    );
    let r = check_faction(&bad, dir.path());
    let e = errors(&r);
    for want in [
        "civilians[0].count: a number of 1 or more",
        "civilians[0].spawn: houses",
        "civilians[0].stray: from 0 to 100",
        "civilians[0].hidden.unit: \"marine\" is not one of the enemy's units",
        "civilians[0].looks[0].folder: no frames in \"nothing\"",
        "civilians[0].looks[1]: has no idle frame",
        "civilians[0].looks[2].id: \"b\" is used twice",
        "civilians[0].looks[2].frames.walk: a civilian's frames are idle, scared, pinned, dead, deadBBQ, buringMan1",
        "civilians[0].looks[2].frames.idle: file \"gone.png\" not found",
        "civilians[0].looks[3]: needs a folder of frames, or frames",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
}

#[test]
fn resources_and_costs_are_checked() {
    let dir = mod_with(&[]);
    let text = format!(
        "{HEADER}
[resources.stamina]
max = 100
regen = 5

[resources.command]
scope = \"commander\"
max = 10
start = 2

[resources.broken]
max = -1

[[skills]]
class = \"scout\"
slot = 2
cost = {{ stamina = 20, fuel = 1 }}

[abilities.cas]
name = \"CAS\"
reveal = 20
cost = {{ command = 3 }}

[abilities.wrong]
name = \"Wrong\"
reveal = 20
cost = {{ stamina = 3 }}

[buffs.sprint]
time = 10
move_bonus = 20
drain = {{ stamina = 4 }}
"
    );
    let r = check_faction(&text, dir.path());
    let e = errors(&r);
    assert!(
        e.iter().any(|m| m.contains("resources.broken.max"))
            && e.iter().any(|m| m.contains("abilities.wrong.cost.stamina")),
        "{e:?}"
    );
    let w = warnings(&r);
    assert!(
        w.iter()
            .any(|m| m.contains("cost.fuel: not a [resources] key")),
        "{w:?}"
    );
    assert!(r.faction.is_none());
    let good = text
        .replace("[resources.broken]\nmax = -1\n", "")
        .replace("cost = { stamina = 3 }", "cost = { command = 1 }");
    let r = check_faction(&good, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let f = r.faction.unwrap();
    assert_eq!(
        f.resources.keys().collect::<Vec<_>>(),
        ["command", "stamina"]
    );
    let s = f.skills.iter().find(|s| s.class == "scout").unwrap();
    let cost = s.cost.clone().unwrap();
    assert_eq!(cost.get("red_army:stamina"), Some(&20.0));
    assert_eq!(cost.get("fuel"), Some(&1.0));
    assert_eq!(
        f.abilities["cas"]
            .cost
            .clone()
            .unwrap()
            .get("red_army:command"),
        Some(&3.0)
    );
    assert_eq!(
        f.abilities["wrong"]
            .cost
            .clone()
            .unwrap()
            .get("red_army:command"),
        Some(&1.0)
    );
    let b = f.buffs.values().find(|b| b.drain.is_some()).unwrap();
    assert_eq!(b.drain.clone().unwrap().get("red_army:stamina"), Some(&4.0));
}

/// A launcher's pose: `<pose>_bazooka` and `<pose>_bazookaFired` are frames of a unit, a variant
/// and a class look while the file has a launcher with that pose; pose is a launcher's, one word.
#[test]
fn launcher_poses() {
    let dir = mod_with(&[
        "weapons/at4.png",
        "units/base/idle.png",
        "units/base/at4_bazooka.png",
        "units/base/AT4_bazookaFired.png",
        "units/base/at4_idle.png",
        "units/desert/at4_bazooka.png",
        "units/engy/at4_bazookaFired.png",
    ]);
    let launcher = "[[ordnance]]\nid = \"at4_shot\"\nkind = \"launcher\"\nsprite = \"weapons/at4.png\"\npose = \"at4\"\n";
    let text = format!(
        "{HEADER}[units.base]\nfolder = \"units/base\"\n\n[[units.base.variants]]\nid = \"desert\"\nfolder = \"units/desert\"\n\n[classes.engy]\nfolder = \"units/engy\"\n\n{launcher}"
    );
    let r = check_faction(&text, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    assert!(
        warnings(&r).iter().any(|w| w.contains("at4_idle.png")),
        "only the launcher's frames: {:?}",
        warnings(&r)
    );
    let f = r.faction.unwrap();
    assert_eq!(f.ordnance[0].pose.as_deref(), Some("at4"));
    let base = &f.frames["allied"];
    assert!(
        base.contains_key("idle")
            && base.contains_key("at4_bazooka")
            && base.contains_key("at4_bazookaFired"),
        "{base:?}"
    );
    assert!(f.unit_art[0].variants[0].frames.contains_key("at4_bazooka"));
    assert!(f.class_looks["engy"].contains_key("at4_bazookaFired"));

    // With no launcher of that pose, they are not frames.
    let r = check_faction(
        &format!(
            "{HEADER}[units.base]\nframes = {{ at4_bazooka = \"units/base/at4_bazooka.png\" }}\n"
        ),
        dir.path(),
    );
    assert!(
        errors(&r)
            .iter()
            .any(|e| e.contains("\"at4_bazooka\" is not a frame")),
        "{:?}",
        r.diagnostics
    );
    // A pose on another kind is left out; a pose of two words is an error.
    let r = check_faction(
        &format!(
            "{HEADER}[[ordnance]]\nid = \"t\"\nsprite = \"weapons/at4.png\"\npose = \"at4\"\n"
        ),
        dir.path(),
    );
    assert!(
        warnings(&r)
            .iter()
            .any(|w| w.contains("pose is a launcher's")),
        "{:?}",
        r.diagnostics
    );
    assert!(r.faction.unwrap().ordnance[0].pose.is_none());
    let r = check_faction(
        &format!("{HEADER}[[ordnance]]\nid = \"l\"\nkind = \"launcher\"\nsprite = \"weapons/at4.png\"\npose = \"at 4\"\n"),
        dir.path(),
    );
    assert!(
        errors(&r)
            .iter()
            .any(|e| e.contains("one word of letters and digits")),
        "{:?}",
        r.diagnostics
    );
}

/// Held launchers: `[launchers]` by the game's ids or a launcher round's, hold points on a unit,
/// a variant and the units that wear it, `<frame>_over` frames, and what is wrong with them.
#[test]
fn held_launchers() {
    let dir = mod_with(&[
        "launchers/faust.png",
        "launchers/faust_fired.png",
        "weapons/at4.png",
        "units/base/idle.png",
        "units/base/bazooka1.png",
        "units/base/bazooka1_over.png",
        "units/base/faustFired.png",
        "units/base/at4_bazooka.png",
        "units/desert/bazooka1.png",
        "units/medic/idle.png",
    ]);
    let launchers = "[launchers.faust]\nimage = \"launchers/faust.png\"\nfired = \"launchers/faust_fired.png\"\ngrip = [10, 4]\n\n[launchers.at4_shot]\nimage = \"weapons/at4.png\"\n\n";
    let units = "[units.base]\nfolder = \"units/base\"\nhold = { bazooka1 = [40, 30, 15], faustFired = false, at4_bazooka = [38, 28] }\n\n[[units.base.variants]]\nid = \"desert\"\nfolder = \"units/desert\"\nhold = { bazooka1 = [41, 30] }\n\n";
    let classes = "[classes.medic]\nfolder = \"units/medic\"\nhold = { bazooka1 = [39, 30] }\n\n";
    let round = "[[ordnance]]\nid = \"at4_shot\"\nkind = \"launcher\"\nsprite = \"weapons/at4.png\"\npose = \"at4\"\n";
    let r = check_faction(
        &format!("{HEADER}{launchers}{units}{classes}{round}"),
        dir.path(),
    );
    assert!(errors(&r).is_empty(), "{:?}", r.diagnostics);
    assert!(
        warnings(&r)
            .iter()
            .any(|w| w.contains("classes.medic.hold.bazooka1")),
        "the look has no bazooka1: {:?}",
        warnings(&r)
    );
    let f = r.faction.unwrap();
    let faust = &f.launchers["faust"];
    assert_eq!(faust.grip, Some([10.0, 4.0]));
    assert!(faust.fired.is_some());
    assert!(f.launchers.contains_key("red_army:at4_shot"));
    assert!(f.frames["allied"].contains_key("bazooka1_over"));
    let hold = &f.holds["allied"];
    assert_eq!(hold["bazooka1"], ResolvedHold::Point([40.0, 30.0, 15.0]));
    assert_eq!(hold["faustFired"], ResolvedHold::Off(false));
    assert_eq!(hold["at4_bazooka"], ResolvedHold::Point([38.0, 28.0, 0.0]));
    // The units that wear the base unit's frames are held where it is (the grunt through the
    // sergeant).
    for (tag, frames) in &f.frames {
        if frames.get("bazooka1") == f.frames["allied"].get("bazooka1") {
            assert_eq!(
                f.holds.get(tag).and_then(|h| h.get("bazooka1")),
                Some(&ResolvedHold::Point([40.0, 30.0, 15.0])),
                "{tag}"
            );
        }
    }
    assert!(f.holds.contains_key("grunt"));
    assert_eq!(
        f.unit_art[0].variants[0].hold["bazooka1"],
        ResolvedHold::Point([41.0, 30.0, 0.0])
    );
    assert_eq!(
        f.class_look_holds["medic"]["bazooka1"],
        ResolvedHold::Point([39.0, 30.0, 0.0])
    );
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(
        json["holds"]["allied"]["bazooka1"],
        serde_json::json!([40.0, 30.0, 15.0])
    );
    assert_eq!(
        json["holds"]["allied"]["faustFired"],
        serde_json::json!(false)
    );

    // An unknown launcher, a hold on a frame without a launcher, a bad point and a bad grip.
    let bad = "[launchers.panzerschreck]\nimage = \"launchers/faust.png\"\n\n[launchers.faust]\nimage = \"launchers/faust.png\"\ngrip = [1]\n\n[units.base]\nfolder = \"units/base\"\nhold = { idle = [1, 2], bazooka1 = [1] }\n";
    let r = check_faction(&format!("{HEADER}{bad}"), dir.path());
    let e = errors(&r);
    assert!(
        e.iter()
            .any(|e| e.contains("\"panzerschreck\" is not a launcher")),
        "{e:?}"
    );
    assert!(
        e.iter()
            .any(|e| e.contains("hold.idle: a hold point goes on")),
        "{e:?}"
    );
    assert!(
        e.iter().any(|e| e.contains("hold.bazooka1: [x, y]")),
        "{e:?}"
    );
    assert!(
        e.iter().any(|e| e.contains("launchers.faust.grip")),
        "{e:?}"
    );

    // Hold points with no launcher draw nothing; a launcher with no hold point neither.
    let r = check_faction(
        &format!(
            "{HEADER}[units.base]\nfolder = \"units/base\"\nhold = {{ bazooka1 = [40, 30] }}\n"
        ),
        dir.path(),
    );
    assert!(
        warnings(&r)
            .iter()
            .any(|w| w.contains("no [launchers.<id>]")),
        "{:?}",
        r.diagnostics
    );
    let r = check_faction(
        &format!("{HEADER}[launchers.faust]\nimage = \"launchers/faust.png\"\n"),
        dir.path(),
    );
    assert!(
        errors(&r).is_empty() && warnings(&r).is_empty(),
        "{:?}",
        r.diagnostics
    );
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.message.contains("no frame has a hold point")),
        "{:?}",
        r.diagnostics
    );
    // An _over frame of a frame that holds no launcher is not a frame.
    let r = check_faction(
        &format!("{HEADER}[units.base]\nframes = {{ idle_over = \"units/base/idle.png\" }}\n"),
        dir.path(),
    );
    assert!(
        errors(&r)
            .iter()
            .any(|e| e.contains("\"idle_over\" is not a frame")),
        "{:?}",
        r.diagnostics
    );
}

/// `[[faction]]` blocks: one per side, each with its own id and name, the shared keys at the
/// top level. They read as the older layout, so the same file in both layouts gives the same
/// faction; a block in the wrong place or with a shared key says where it goes.
#[test]
fn faction_blocks_hold_one_side_each() {
    let dir = mod_with(&["v/tiger.png"]);
    let blocks = "schema = 1

[[weapons]]
tag = \"k98_east\"
based_on = \"k98\"

[buffs.steady]
pin_resist = 10

[[faction]]
id = \"red_army\"
name = \"Red Army\"
replaces = \"allied\"
side_name = \"Soviet\"

[faction.ranks]
soldier = [\"Ryadovoy\"]

[[faction]]
id = \"east_army\"
name = \"East Army\"
replaces = \"axis\"
side_name = \"German\"
spawn_swap = { k98 = \"k98_east\" }

[[faction.vehicles]]
reskin = \"tiger\"
body = \"v/tiger.png\"

[[faction.waves]]
wave = [1, 3]
units = [{ unit = \"ss\", count = 2 }]
";
    let r = check_faction(blocks, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let allied = r.faction.as_ref().unwrap();
    let axis = r.other.as_ref().unwrap();
    assert_eq!((allied.replaces, axis.replaces), (Side::Allied, Side::Axis));
    assert_eq!(
        (allied.side_id.as_str(), axis.side_id.as_str()),
        ("red_army", "east_army")
    );
    assert_eq!(
        axis.id, "red_army",
        "shared entries are named by the first block's id"
    );
    assert_eq!(
        (axis.name.as_str(), axis.side_name.as_deref()),
        ("East Army", Some("German"))
    );
    assert_eq!(axis.vehicles.len(), 1);
    assert_eq!(
        axis.spawn_swap.get("k98").map(String::as_str),
        Some("k98_east")
    );
    assert!(allied.spawn_swap.is_empty() && allied.vehicles.is_empty());
    assert!(
        !axis.waves.is_empty(),
        "a block's waves are the file's, used by the Axis side"
    );
    assert!(allied.weapons.iter().any(|w| w.tag == "k98_east"));

    // The older layout gives the half its own id too.
    let old = format!("{HEADER}\n[axis]\nid = \"east_army\"\nname = \"East Army\"\n");
    let r = check_faction(&old, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert_eq!(r.other.as_ref().unwrap().side_id, "east_army");
    assert_eq!(r.faction.as_ref().unwrap().side_id, "red_army");
    let bad_id = format!("{HEADER}\n[axis]\nid = \"East Army\"\n");
    assert!(errors(&check_faction(&bad_id, dir.path()))
        .iter()
        .any(|m| m.contains("axis.id \"East Army\" must use only lowercase")));

    // What goes where.
    let wrong = "schema = 1
units = { base = { folder = \"u\" } }

[[faction]]
id = \"a\"
name = \"A\"
replaces = \"allied\"
weapons = []

[[faction]]
id = \"b\"
name = \"B\"
replaces = \"allied\"

[axis]
name = \"x\"
";
    let e = errors(&check_faction(wrong, dir.path()));
    let has = |s: &str| e.iter().any(|m| m.contains(s));
    assert!(has("units: with [[faction]] blocks, units is one side's; put it in that side's block (faction.units)."), "{e:?}");
    assert!(has("[[faction]] block 1 (allied): weapons is shared by both sides; put it at the top level"), "{e:?}");
    assert!(
        has("[[faction]] block 2 (allied): two blocks replace the allied side."),
        "{e:?}"
    );
    assert!(
        has("[axis]: with [[faction]] blocks, that side is a [[faction]] block of its own"),
        "{e:?}"
    );
    let single = "schema = 1\n[faction]\nid = \"a\"\n";
    assert!(errors(&check_faction(single, dir.path()))
        .iter()
        .any(|m| m.contains("write each side as a [[faction]] block, with double brackets")));

    // The header reads either layout.
    std::fs::write(dir.path().join(FACTION_FILE), blocks).unwrap();
    let h = read_faction_header(dir.path()).unwrap();
    assert_eq!(
        (h.id.as_str(), h.replaces, h.other),
        ("red_army", Side::Allied, Some(Side::Axis))
    );
}

/// Both editor schemas take every sector of the game's, by number and name, wherever a `where`
/// block stands, and every map builder in a `[campaign]` entry.
#[test]
fn json_schemas_know_every_sector_and_builder() {
    fn walk<'a>(
        v: &'a serde_json::Value,
        key: &str,
        path: &str,
        out: &mut Vec<(String, &'a serde_json::Value)>,
    ) {
        if let Some(map) = v.as_object() {
            for (k, x) in map {
                let at = format!("{path}/{k}");
                if k == key {
                    out.push((at.clone(), x));
                }
                walk(x, key, &at, out);
            }
        }
        for (i, x) in v.as_array().into_iter().flatten().enumerate() {
            walk(x, key, &format!("{path}/{i}"), out);
        }
    }
    let faction: serde_json::Value = serde_json::from_str(FACTION_JSON_SCHEMA).unwrap();
    let qm = crate::manifest::generate_qm_toml_schema();
    let last = vanilla::SECTORS.len();
    let sectors: Vec<&str> = vanilla::SECTORS.iter().map(|s| s.0).collect();
    let builders: Vec<&str> = vanilla::MAP_BUILDERS.iter().map(|b| b.0).collect();
    for (name, schema) in [("faction", &faction), ("qm", &qm)] {
        let found = |key: &str| {
            let mut out = Vec::new();
            walk(schema, key, name, &mut out);
            assert!(!out.is_empty(), "{name}: no {key}");
            out
        };
        let listed = |at: &str, items: &serde_json::Value| {
            assert_eq!(items["oneOf"][0]["maximum"], last, "{at}");
            assert_eq!(items["oneOf"][1]["enum"], serde_json::json!(sectors), "{at}");
        };
        for (at, v) in found("not_in") {
            listed(&at, &v["items"]);
        }
        for (at, v) in found("sectors") {
            listed(&at, &v["oneOf"][0]["items"]);
            let pattern = v["oneOf"][1]["propertyNames"]["pattern"].as_str().unwrap();
            let re = regex::Regex::new(pattern).unwrap();
            for n in 1..=last {
                assert!(re.is_match(&n.to_string()), "{at}: {n}");
            }
            for s in &sectors {
                assert!(re.is_match(s), "{at}: {s}");
            }
            for bad in ["0".to_string(), (last + 1).to_string(), "elsewhere".into()] {
                assert!(!re.is_match(&bad), "{at}: {bad}");
            }
        }
        for (at, v) in found("builder") {
            assert_eq!(v["anyOf"][0]["enum"], serde_json::json!(builders), "{at}");
            // A map type's key too, another mod's with its id in front, as the loader takes them.
            let re = regex::Regex::new(v["anyOf"][1]["pattern"].as_str().unwrap()).unwrap();
            for good in ["old_town", "other_mod:old_town"] {
                assert!(re.is_match(good), "{at}: {good}");
            }
            for bad in ["old town", "other_mod:", ":old_town"] {
                assert!(!re.is_match(bad), "{at}: {bad}");
            }
        }
        for (at, v) in found("description") {
            let text = v.as_str().unwrap_or_default();
            assert!(
                !text.contains("by number 1 to ")
                    || text.contains(&format!("by number 1 to {last} ")),
                "{at}: {text}"
            );
        }
    }
    let text = qm["properties"]["campaign"]["description"].as_str().unwrap();
    assert!(text.contains(&builders.join(", ")), "{text}");
}

/// The editor schema's `[[faction]]` block and half take the keys the loader reads there.
#[test]
fn json_schema_knows_the_blocks() {
    let schema: serde_json::Value = serde_json::from_str(FACTION_JSON_SCHEMA).unwrap();
    let keys = |def: &str| -> BTreeSet<String> {
        schema["definitions"][def]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let mut block: BTreeSet<String> = BLOCK_HEADER_KEYS
        .iter()
        .chain(SIDE_KEYS)
        .map(|k| k.to_string())
        .collect();
    block.extend(["campaign", "waves", "civilians"].map(String::from));
    assert_eq!(keys("faction_block"), block);
    let mut half: BTreeSet<String> = SIDE_KEYS.iter().map(|k| k.to_string()).collect();
    half.extend(["id", "name", "side_name", "description"].map(String::from));
    assert_eq!(keys("side_half"), half);
    assert!(schema["properties"]["faction"]["items"]["$ref"] == "#/definitions/faction_block");
}

/// Each line of the game's vehicle spawns, with the tags the spawn makes: a literal
/// `.tag = "x"`, or `.tag = tag` in a spawn that takes the tag (`spawnMobileArty("wespe")`).
/// False when the decompile is not there.
fn each_spawn_line(mut f: impl FnMut(&str, &str)) -> bool {
    let dir = crate::dev_decompile!().join("includes");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("decompile/ not found; skipped");
        return false;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "lua"))
        .collect();
    files.sort();
    let texts: Vec<String> = files
        .iter()
        .map(|f| String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned())
        .collect();
    let all = texts.concat();
    let tag_re = regex::Regex::new(
        r#"deployedVehicles\[#player\.deployedVehicles\]\.tag\s*=\s*"([A-Za-z0-9_]+)""#,
    )
    .unwrap();
    let param_re =
        regex::Regex::new(r"deployedVehicles\[#player\.deployedVehicles\]\.tag\s*=\s*tag\b")
            .unwrap();
    let fn_re = regex::Regex::new(r"^(?:local )?function (\w+)\(").unwrap();
    for text in &texts {
        let mut tags: Vec<String> = Vec::new();
        let mut func = String::new();
        for line in text.lines() {
            if let Some(c) = fn_re.captures(line) {
                tags.clear();
                func = c[1].to_string();
            }
            if let Some(c) = tag_re.captures(line) {
                tags = vec![c[1].to_string()];
            } else if param_re.is_match(line) {
                let call = regex::Regex::new(&format!(r#"\b{}\("(\w+)"\)"#, regex::escape(&func)))
                    .unwrap();
                tags = call.captures_iter(&all).map(|c| c[1].to_string()).collect();
            }
            for t in &tags {
                f(t, line);
            }
        }
    }
    true
}

/// `vanilla::VEHICLE_DRAW` is what the game's spawn functions set: a tag's turret, and whether
/// it draws its driver and gunner images.
#[test]
fn vehicle_draw_matches_the_spawns() {
    let flag_re = regex::Regex::new(r"\]\.(showDriver|showGunner|turret)\s*=\s*(\d+)").unwrap();
    let mut seen: BTreeMap<String, (bool, bool, bool)> = BTreeMap::new();
    let found = each_spawn_line(|t, line| {
        if let Some(c) = flag_re.captures(line) {
            let e = seen.entry(t.to_string()).or_default();
            let on = &c[2] == "1";
            match &c[1] {
                "turret" => e.0 = on,
                "showDriver" => e.1 = on,
                _ => e.2 = on,
            }
        }
    });
    if !found {
        return;
    }
    let table: BTreeMap<String, (bool, bool, bool)> = vanilla::VEHICLE_DRAW
        .iter()
        .map(|(t, a, b, c)| (t.to_string(), (*a, *b, *c)))
        .collect();
    assert_eq!(table, seen);
    assert_eq!(vanilla::vehicle_draw("jeep"), Some((true, true, true)));
    assert_eq!(vanilla::vehicle_draw("sherman"), Some((true, false, false)));
}

/// VEHICLE_TURRET is each tag's last turretSpeed and armor in the decompile's spawns.
#[test]
fn vehicle_turret_matches_the_spawns() {
    let flag_re =
        regex::Regex::new(r"\]\.(turretSpeed|armor)\s*=\s*([0-9.]+)\s*(?:--.*)?$").unwrap();
    let mut seen: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    let found = each_spawn_line(|t, line| {
        if let Some(c) = flag_re.captures(line.trim_end()) {
            let e = seen.entry(t.to_string()).or_default();
            if &c[1] == "turretSpeed" {
                e.0 = Some(c[2].to_string());
            } else {
                e.1 = Some(c[2].to_string());
            }
        }
    });
    if !found {
        return;
    }
    let seen: BTreeMap<String, (f64, u8)> = seen
        .into_iter()
        .map(|(t, (s, a))| {
            (
                t,
                (s.unwrap().parse().unwrap(), a.unwrap().parse().unwrap()),
            )
        })
        .collect();
    let table: BTreeMap<String, (f64, u8)> = vanilla::VEHICLE_TURRET
        .iter()
        .map(|(t, s, a)| (t.to_string(), (*s, *a)))
        .collect();
    assert_eq!(table, seen);
    assert_eq!(vanilla::vehicle_turret("sherman"), Some((0.418, 2)));
}

/// vanilla_sounds.txt is the decompile's sounds, read by the rules of
/// tools/gen_vanilla_sounds.py: each global loaded with newSource (a loop's numbers spelled
/// out), numbered globals made a set when there are two or more or the code rolls the name, the
/// counts rolled, and the functions that play each.
#[test]
fn vanilla_sounds_match_the_decompile() {
    use std::collections::BTreeSet;
    let dir = crate::dev_decompile!();
    if !dir.join("main.lua").is_file() {
        eprintln!("decompile/ not found; skipped");
        return;
    }
    let direct = regex::Regex::new(
        r#"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.audio\.newSource\(\s*"([^"]+)""#,
    )
    .unwrap();
    // mnbMusic: a function gives the path, the usual one last on its first line.
    let given = regex::Regex::new(
        r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.audio\.newSource\(\s*\w+\.(\w+)\(",
    )
    .unwrap();
    let looped = regex::Regex::new(
        r#"_G\[\s*"([A-Za-z_][A-Za-z0-9_]*)"\s*\.\.\s*([A-Za-z_]\w*)\s*\]\s*=\s*love\.audio\.newSource\(\s*"([^"]*)""#,
    )
    .unwrap();
    let for_re =
        regex::Regex::new(r"\bfor\s+([A-Za-z_]\w*)\s*=\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*\d+\s*)?do\b")
            .unwrap();
    let func = regex::Regex::new(r"^\s*(?:local\s+)?function\s+([\w.:]+)").unwrap();
    let rolled_re =
        regex::Regex::new(r#""([A-Za-z_][A-Za-z0-9_]*)"\s*\.\.\s*randNbr\((\d+)\)"#).unwrap();
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "moonshine") {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "lua") {
                files.push(p);
            }
        }
    }
    files.sort();
    let texts: Vec<(String, Vec<String>)> = files
        .iter()
        .map(|f| {
            let t = String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned();
            (
                f.file_name().unwrap().to_string_lossy().into_owned(),
                t.lines().map(str::to_string).collect(),
            )
        })
        .collect();
    let folder_of = |p: &str| {
        p.rsplit_once('/')
            .map_or(String::new(), |(d, _)| d.to_string())
    };
    // global -> (folder, file, from a loop)
    type Member = (String, String, bool);
    let mut members: BTreeMap<String, Member> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut add = |members: &mut BTreeMap<String, Member>, g: String, folder: Member| {
        if let std::collections::btree_map::Entry::Vacant(e) = members.entry(g.clone()) {
            order.push(g);
            e.insert(folder);
        }
    };
    for (_, lines) in &texts {
        for (i, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("--") {
                continue;
            }
            if let Some(m) = direct.captures(line) {
                let base = m[2].rsplit('/').next().unwrap_or("");
                let stem = base.rsplit_once('.').map_or(base, |(s, _)| s).to_string();
                add(
                    &mut members,
                    m[1].to_string(),
                    (folder_of(&m[2]), stem, false),
                );
                continue;
            }
            if let Some(m) = given.captures(line) {
                let head = format!(".{}(", &m[2]);
                let path = texts.iter().flat_map(|(_, l)| l.windows(2)).find_map(|w| {
                    (w[0].starts_with("function ") && w[0].contains(&head))
                        .then(|| w[1].rsplit('\'').nth(1).unwrap_or("").to_string())
                });
                let path = path.expect("the function that gives the path");
                let base = path.rsplit('/').next().unwrap_or("");
                let stem = base.rsplit_once('.').map_or(base, |(s, _)| s).to_string();
                add(&mut members, m[1].to_string(), (folder_of(&path), stem, false));
                continue;
            }
            let Some(m) = looped.captures(line) else {
                continue;
            };
            let bounds = (i.saturating_sub(39)..=i).rev().find_map(|j| {
                for_re
                    .captures_iter(&lines[j])
                    .filter(|c| c[1] == m[2])
                    .last()
                    .map(|c| (c[2].parse::<u32>().unwrap(), c[3].parse::<u32>().unwrap()))
            });
            let (a, b) = bounds.expect("a looped load without its loop");
            for n in a..=b {
                let base = m[3].rsplit('/').next().unwrap_or("").to_string();
                add(
                    &mut members,
                    format!("{}{n}", &m[1]),
                    (folder_of(&m[3]), base, true),
                );
            }
        }
    }
    let mut rolled: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for (_, lines) in &texts {
        for line in lines.iter().filter(|l| !l.trim_start().starts_with("--")) {
            for c in rolled_re.captures_iter(line) {
                rolled
                    .entry(c[1].to_string())
                    .or_default()
                    .insert(c[2].parse().unwrap());
            }
        }
    }
    let split = |g: &str| {
        let digits = g.len() - g.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        (digits > 0 && digits < g.len()).then(|| g.split_at(g.len() - digits).0.to_string())
    };
    let mut by_prefix: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for g in &order {
        if let Some(p) = split(g) {
            by_prefix.entry(p).or_default().push(g.clone());
        }
    }
    // name -> (pool, folder, files, file)
    let mut fams: BTreeMap<String, (bool, String, u32, String)> = BTreeMap::new();
    for (p, gs) in &by_prefix {
        if gs.len() >= 2 || rolled.contains_key(p) {
            let (folder, file, looped) = members[&gs[0]].clone();
            let file = if looped {
                file
            } else {
                file.trim_end_matches(|c: char| c.is_ascii_digit())
                    .to_string()
            };
            fams.insert(p.clone(), (true, folder, gs.len() as u32, file));
        }
    }
    let taken: BTreeSet<&String> = by_prefix
        .iter()
        .filter(|(p, _)| fams.contains_key(*p))
        .flat_map(|(_, gs)| gs)
        .collect();
    for g in &order {
        if !taken.contains(g) && !fams.contains_key(g) {
            let (folder, file, _) = members[g].clone();
            fams.insert(g.clone(), (false, folder, 1, file));
        }
    }
    let mut played: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let pats: Vec<(String, regex::Regex)> = fams
        .iter()
        .map(|(n, (pool, _, _, _))| {
            let e = regex::escape(n);
            let re = if *pool {
                format!(r#""{e}"\s*\.\."#)
            } else {
                format!(r#"(?:^|[^\w.]){e}\s*[:.]\s*(?:play|clone)\b|_G\[\s*"{e}"\s*\]"#)
            };
            (n.clone(), regex::Regex::new(&re).unwrap())
        })
        .collect();
    for (file, lines) in &texts {
        let mut at = "?".to_string();
        for line in lines {
            if let Some(c) = func.captures(line) {
                at = c[1].to_string();
            }
            if line.trim_start().starts_with("--") || line.contains("newSource") {
                continue;
            }
            for (n, re) in &pats {
                if line.contains(n.as_str()) && re.is_match(line) {
                    played
                        .entry(n.clone())
                        .or_default()
                        .insert(format!("{file}:{at}"));
                }
            }
        }
    }
    // name, pool, folder, files, rolled, played, file
    type Row = (String, bool, String, u32, Vec<u32>, Vec<String>, String);
    let mut want: Vec<Row> = fams
        .iter()
        .map(|(n, (pool, folder, count, file))| {
            let r = if *pool {
                rolled
                    .get(n)
                    .map(|s| s.iter().copied().collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let p = played
                .get(n)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            (n.clone(), *pool, folder.clone(), *count, r, p, file.clone())
        })
        .collect();
    want.sort_by_key(|w| (w.0.to_ascii_lowercase(), w.0.clone()));
    let have: Vec<Row> = vanilla::game_sounds()
        .iter()
        .map(|s| {
            (
                s.name.to_string(),
                s.pool,
                s.folder.to_string(),
                s.files,
                s.rolled.clone(),
                s.played.iter().map(|p| p.to_string()).collect(),
                s.file.to_string(),
            )
        })
        .collect();
    assert_eq!(have.len(), want.len());
    for (h, w) in have.iter().zip(&want) {
        assert_eq!(h, w);
    }
    let contact = vanilla::game_sound("contact").unwrap();
    assert_eq!(
        (contact.pool, contact.files, contact.folder),
        (true, 35, "sounds/vo/allied")
    );
    assert_eq!(
        vanilla::game_sound("alliedHurt").unwrap().rolled,
        [10, 30, 35]
    );
    assert!(vanilla::is_game_sound("mnbMusic"));
    assert!(vanilla::is_game_sound("contact35") && !vanilla::is_game_sound("contact36"));
    assert!(vanilla::is_game_sound("rainSound") && !vanilla::is_game_sound("rainSound1"));
    assert_eq!(vanilla::near_sounds("Contact").first(), Some(&"contact"));
}

/// Names and ranks of the Germans, sounds the game does not have, and vehicle numbers the game
/// never goes by: each a warning, and nothing for the ones that work.
#[test]
fn what_changes_nothing_is_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.wav"), "a").unwrap();
    let head = "schema = 1\nid = \"example_army\"\nname = \"Example Army\"\n";
    let body = r#"
[sounds]
contact = "a.wav"
contact3 = "a.wav"
rainSond = "a.wav"
exampleShot = "a.wav"
[[weapons]]
reskin = "m1"
name = "Example Rifle"
sound = "exampleShot"
[names]
last = ["Vogel"]
[ranks]
soldier = ["One"]
[[vehicles]]
reskin = "tiger"
call_signs = ["Brunhilde"]
stats = { coax_damage = 5, coax_max_burst = 5, max_morale = 97 }
scale = { max_passengers = 2 }
"#;
    let r = check_faction(&format!("{head}replaces = \"axis\"\n{body}"), dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    let w = warnings(&r);
    for want in [
        "names: on the Axis side",
        "ranks.soldier: the game shows",
        "sounds.contact: the game has 35 sounds",
        "sounds.rainSond: the game has no sound rainSond",
        "stats.coax_damage: no effect",
        "scale.max_passengers: no effect",
    ] {
        assert!(w.iter().any(|m| m.contains(want)), "{want}: {w:?}");
    }
    for not in ["sounds.contact3:", "exampleShot", "coax_max_burst:", "max_morale", "call signs"] {
        assert!(!w.iter().any(|m| m.contains(not)), "{not}: {w:?}");
    }
    let f = r.faction.unwrap();
    assert_eq!(f.weapons[0].name.as_deref(), Some("Example Rifle"));
    assert_eq!(f.vehicles[0].call_signs, ["Brunhilde"]);
    assert!(f.vehicles[0].spawner.is_none());

    let r = check_faction(&format!("{head}replaces = \"allied\"\n{body}"), dir.path());
    let w = warnings(&r);
    assert!(
        !w.iter()
            .any(|m| m.starts_with("names") || m.starts_with("ranks")),
        "{w:?}"
    );
}

/// `WEAPONS` counts what the game's code compares a weapon's tag with.
#[test]
fn weapon_checks_fit_the_games_code() {
    let base = crate::dev_decompile!();
    if !base.join("main.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return;
    }
    let mut code = std::fs::read_to_string(base.join("main.lua")).unwrap();
    for e in std::fs::read_dir(base.join("includes")).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "lua") {
            code.push('\n');
            code.push_str(&String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()));
        }
    }
    let code: Vec<&str> = code
        .lines()
        .filter(|l| !l.trim_start().starts_with("--"))
        .collect();
    let code = code.join("\n");
    for (tag, n) in vanilla::WEAPONS {
        // A soldier's weapon, and in a letter the weapon that killed him.
        let check = format!(r#"(?:weapon\.tag|w\.weapon) *[=~]= *"{tag}""#);
        let found = regex::Regex::new(&check).unwrap().find_iter(&code).count();
        assert_eq!(found, *n, "{tag}");
    }
}

#[test]
fn guns_poses_issue_and_steady_morale_are_checked() {
    let dir = mod_with(&["units/base/idle.png", "units/base/thrust_attack1.png"]);
    let good = format!(
        r#"{HEADER}
[units.base]
folder = "units/base"
[buffs.cheer]
morale_per_second = 2
[weapon_kinds.spike]
pose = {{ name = "thrust", attack1 = {{ view = "top", forward = -8 }} }}
[[weapons]]
reskin = "m1"
kind = "spike"
[standard_issue]
keep = ["ppsh41"]
default = "m1"
classes = {{ gunner = "bar" }}
[abilities.band]
name = "Band"
reinforce = {{ soldiers = [{{ unit = "french", count = 3 }}] }}
per_rarity = {{ soldiers = 1 }}
[[vehicles]]
reskin = "m10"
fixed_gun = true
dismounts = {{ unit = "grunt", count = 3, gibs = 100 }}
turrets = [{{ id = "f", gun = {{ crew = "driver", flame = {{ range = 200 }} }} }}]
[sprites]
icone = "units/base/idle.png"
"#
    );
    let r = check_faction(&good, dir.path());
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
    assert!(
        !warnings(&r)
            .iter()
            .any(|w| w.contains("thrust") || w.contains("icone") || w.contains("fixed_gun")),
        "{:?}",
        warnings(&r)
    );
    let f = r.faction.unwrap();
    assert!(f.frames["allied"].contains_key("thrust_attack1"));
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(json["weapons"][0]["behaviour"]["pose"]["name"], "thrust");
    assert_eq!(
        json["weapons"][0]["behaviour"]["pose"]["attack1"]["forward"],
        -8.0
    );
    assert_eq!(json["standard_issue"]["classes"]["gunner"], "bar");
    assert_eq!(json["vehicles"][0]["fixed_gun"], true);
    assert_eq!(json["vehicles"][0]["dismounts"]["gibs"], 100.0);

    let bad = format!(
        r#"{HEADER}
[weapon_kinds.spike]
pose = {{ name = "two words", dead = {{ view = "top" }}, idle = {{ view = "back", scale = 0 }} }}
[[weapons]]
reskin = "m1"
kind = "spike"
[standard_issue]
keep = ["nothing"]
classes = {{ cook = "m1" }}
[[vehicles]]
reskin = "jeep"
fixed_gun = true
dismounts = {{ unit = "grunt", gibs = 200 }}
turrets = [{{ id = "f", gun = {{ crew = "cook", flame = {{ cone = 90 }} }} }}]
"#
    );
    let r = check_faction(&bad, dir.path());
    let (e, w) = (errors(&r), warnings(&r));
    for want in [
        "pose.name: \"two words\"",
        "pose.dead: not a state",
        "pose.idle.view: \"back\"",
        "pose.idle.scale: more than 0",
        "standard_issue.keep[0]: \"nothing\"",
        "standard_issue.classes.cook: not a class",
        "dismounts.gibs: a percent",
        "gun.crew: \"cook\"",
        "gun.flame.cone: degrees",
    ] {
        assert!(e.iter().any(|m| m.contains(want)), "{want}: {e:?}");
    }
    assert!(
        w.iter().any(|m| m.contains("\"jeep\" has no main gun")),
        "{w:?}"
    );
}

#[test]
fn a_placed_fire_is_checked() {
    let list: Vec<PlaceDef> = toml::from_str::<BTreeMap<String, Vec<PlaceDef>>>(
        "place = [{ object = \"fire\", size = 8, time = \"lasting\" }, { object = \"fire\", time = 20, spreads = true, rotation = 5 }, { object = \"crate\", time = 5 }]",
    )
    .unwrap()
    .remove("place")
    .unwrap();
    let mut diags = Vec::new();
    assert!(check_place("map", &list, PlaceOn::Map, &mut diags));
    let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(text.len(), 2, "{text:?}");
    assert!(text[0].contains("place[1]: a fire has no image"));
    assert!(text[1].contains("place[2]: time and spreads are a fire's"));
}
