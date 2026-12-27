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
    presets.extend(vanilla::OTHER_EXPLOSIONS);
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

[[explosions]]
id = "shell"
based_on = "pakExplosion"

[[ordnance]]
id = "m67"
sprite = "grenades/m67.png"
explosion = "big_frag"
replaces = "frag"
skill = { class = "light", slot = 4, icon = "icons/m67.png" }

[[ordnance]]
id = "barrage"
kind = "artillery"
explosion = "tigerExplosion"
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
    assert_eq!(out.explosions[1].based_on, "pakExplosion");
    assert_eq!(out.ordnance[1].explosion, "tigerExplosion");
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
                add(
                    &mut members,
                    m[1].to_string(),
                    (folder_of(&path), stem, false),
                );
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
    for not in [
        "sounds.contact3:",
        "exampleShot",
        "coax_max_burst:",
        "max_morale",
        "call signs",
    ] {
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
