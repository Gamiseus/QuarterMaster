//! The battle's camera (`QM.Camera`) in the game's code, in two parts:
//!
//! - `CAMERA`, for a mod that lists `camera` or `tall_maps`: what the game draws on the screen
//!   stays there, and what is on the map goes with it, when the camera leaves the top of the map
//!   or zooms.
//! - `TALL`, for a mod that lists `tall_maps`: the places the game keeps a battle inside y 0 to
//!   720 read the map's height (`__qm_h`, camera_runtime.lua) instead, and what comes in at a
//!   random height, aircraft and their loads included, comes near the squad (`__qm_y`).
//!
//! Without either feature a map type's height is for the generator only. On a map 720 high at
//! zoom 1 each gives the game's own value. The landing, Mazocore and map
//! building keep theirs.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{CAMERA_FEATURE, TALL_MAPS_FEATURE};

const ENGINE: &str = "includes/urb_engine.lua";
const AI: &str = "includes/ai.lua";
const BC: &str = "includes/bcChecks.lua";
const MNB2: &str = "includes/mnb2.lua";
const DRAW: &str = "includes/drawFiles.lua";

type Site = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    usize,
);

/// Limits: `y > 720`, `targety = 710` and their like, kept as far from the edge as they were.
const LIMIT: &str = r"((?:\b|\.)(?:blasty|targety|frenchyy|volks_y|tempy|y)[ \t]*(?:[<>]=?|=)[ \t]*)(71[0-9]|72[01]|900|1000|1010|1020|1520)\b";
const LIMIT_TO: &str = "${1}(__qm_h()-720+${2})";
/// A random height for whoever or whatever comes in.
const COMES: &str =
    r"(\.(?:y|targety|arg3|fragy)[ \t]*=[ \t]*\(?(?:100\+)?)randNbr\((500|520|600)\)";

/// (id, file, pattern, payload, times).
pub const CAMERA: &[Site] = &[
    (
        "qm_camera_camera",
        ENGINE,
        r"(player\.masterScreeny (?:>|=) )4280\b",
        "${1}(__qm_h()-720)",
        2,
    ),
    (
        "qm_camera_camera_top",
        ENGINE,
        r"(player\.masterScreeny (?:<|=) )-5000\b",
        "${1}0",
        2,
    ),
    (
        "qm_camera_banner",
        DRAW,
        r"(player\.fightIntensityRecord, 0\+player\.screenx, )50(, 1280)",
        "${1}50+player.screeny${2}",
        1,
    ),
    (
        "qm_camera_cues",
        ENGINE,
        r"(player\.textCue\[#player\.textCue\]\.y = )(200|300|350)\b",
        "${1}player.screeny + ${2}",
        2,
    ),
    (
        "qm_camera_cues_mnb2",
        MNB2,
        r"(player\.textCue\[#player\.textCue\]\.y = )(200|300|350)\b",
        "${1}player.screeny + ${2}",
        1,
    ),
    // Older announcements move up from the newest's height.
    (
        "qm_camera_cues_stack",
        MNB2,
        r"(local place = )350\b",
        "${1}player.screeny + 350",
        1,
    ),
    (
        "qm_camera_map",
        DRAW,
        r#"(love\.graphics\.translate\(-player\.screenx, -player\.screeny\)\r?\n[ \t]*if landingTime then)"#,
        r#"__qm_draw_map() ${1}"#,
        1,
    ),
    (
        "qm_camera_weather",
        DRAW,
        r#"(if Mazocore\.active\(player\) then\r?\n[ \t]*Mazocore\.Weather\.draw\(player\))"#,
        r#"__qm_flat(true) ${1}"#,
        1,
    ),
    (
        "qm_camera_weather_end",
        DRAW,
        r#"(if\(showLOS == 1\) then)"#,
        r#"__qm_flat(false) ${1}"#,
        1,
    ),
    (
        "qm_camera_lines",
        DRAW,
        r#"(if #player\.textCue > 0 then)"#,
        r#"__qm_flat(true) ${1}"#,
        1,
    ),
    (
        "qm_camera_line_at",
        DRAW,
        r#"local x,y=cue\.x-100,cue\.y-50"#,
        r#"local x,y=__qm_seen(cue.x,cue.y) x,y=x-100,y-50"#,
        1,
    ),
    (
        "qm_camera_lines_end",
        DRAW,
        r#"(if\(#player\.damageCue > 0\) then)"#,
        r#"__qm_flat(false) ${1}"#,
        1,
    ),
    (
        "qm_camera_banner_flat",
        DRAW,
        r#"(if\(majorTimer > 255\) then)"#,
        r#"__qm_flat(true) ${1}"#,
        1,
    ),
    (
        "qm_camera_banner_end",
        DRAW,
        r#"(if player\.iconCue and #player\.iconCue > 0 then)"#,
        r#"__qm_flat(false) ${1}"#,
        1,
    ),
    (
        "qm_camera_ui_cues",
        DRAW,
        r#"(if\(#player\.uiCue > 0\) then)"#,
        r#"__qm_flat(true) ${1}"#,
        1,
    ),
    (
        "qm_camera_ui_cues_end",
        DRAW,
        r#"(for i=1, #player\.planes, 1 do)"#,
        r#"__qm_flat(false) ${1}"#,
        1,
    ),
    (
        "qm_camera_flash",
        DRAW,
        r#"(if\(lightningFlash == 1\) then)"#,
        r#"__qm_flat(true) ${1}"#,
        1,
    ),
    (
        "qm_camera_flash_at",
        DRAW,
        r#"("fill", 0\+player\.screenx,)0(, 1280,720\))"#,
        r#"${1}player.screeny${2}"#,
        1,
    ),
    (
        "qm_camera_bar",
        DRAW,
        r#"(?m)^(  )(displayMousePromptIcons\(\))"#,
        r#"${1}__qm_flat(false) ${2} __qm_hud()"#,
        1,
    ),
    (
        "qm_camera_rain",
        DRAW,
        r#"randNbr\(1320\)-300"#,
        r#"player.screeny+randNbr(1320)-300"#,
        1,
    ),
    (
        "qm_camera_far",
        DRAW,
        r#"(player\.screenx, player\.screeny\)< )1000\)"#,
        r#"${1}__qm_far(1000))"#,
        1,
    ),
    (
        "qm_camera_pointer",
        ENGINE,
        r#"(for i, button in ipairs\(buttons\) do)(\r?\n[ \t]*if button\.status == "active" and button\.mouseOver)"#,
        r#"${1} local x, y = __qm_point(button)${2}"#,
        1,
    ),
    (
        "qm_camera_trench_arrows",
        MNB2,
        r#"\b(mnb2BackIcon, )(trenchPos [-+] 200, 320)"#,
        r#"${1}__qm_sx(trenchPos) - trenchPos + ${2}"#,
        2,
    ),
    (
        "qm_camera_trench_orders",
        ENGINE,
        r#"(Button\.new\()(trenchPos [-+] (?:225|175), 295)"#,
        r#"${1}__qm_sx(trenchPos) - trenchPos + ${2}"#,
        2,
    ),
    (
        "qm_camera_trench_through",
        "includes/trenchFeatures.lua",
        r#"return 5\*2000\+200,320"#,
        r#"return __qm_sx(5*2000)+200,320"#,
        1,
    ),
    (
        "qm_camera_trench_forward",
        "includes/trench.lua",
        r#"math\.abs\(2000 \* o - playerPos\)"#,
        r#"math.abs(__qm_sx(2000 * o) - playerPos)"#,
        1,
    ),
    (
        "qm_camera_trench_back",
        "includes/trench.lua",
        r#"math\.abs\(trenchPos - playerPos\)"#,
        r#"math.abs(__qm_sx(trenchPos) - playerPos)"#,
        1,
    ),
];

/// (id, file, pattern, payload, times), in the order they are applied: the ones for a family's
/// odd lines come before the family.
pub const TALL: &[Site] = &[
    (
        "qm_tall_shells",
        ENGINE,
        r"\bblasty = randNbr\(720\)",
        "blasty = __qm_shell(blasty)",
        7,
    ),
    (
        "qm_tall_wander",
        ENGINE,
        r"\b(dude|soldier)(\.targety[ \t]*=[ \t]*)randNbr\(720\)",
        "${1}${2}__qm_near(${1}.y)",
        5,
    ),
    (
        "qm_tall_wander_ai",
        AI,
        r"\b(dude|soldier)(\.targety[ \t]*=[ \t]*)randNbr\(720\)",
        "${1}${2}__qm_near(${1}.y)",
        2,
    ),
    ("qm_tall_limits", ENGINE, LIMIT, LIMIT_TO, 36),
    ("qm_tall_limits_ai", AI, LIMIT, LIMIT_TO, 17),
    ("qm_tall_limits_bc", BC, LIMIT, LIMIT_TO, 4),
    ("qm_tall_limits_mnb2", MNB2, LIMIT, LIMIT_TO, 2),
    (
        "qm_tall_limits_burst",
        "includes/weapons.lua",
        LIMIT,
        LIMIT_TO,
        1,
    ),
    (
        "qm_tall_shells_edge",
        ENGINE,
        r"\bmath\.min\(720, blasty\)",
        "math.min(__qm_h(), blasty)",
        2,
    ),
    (
        "qm_tall_edge_ai",
        AI,
        r"\b10 or 710\b",
        "10 or (__qm_h()-10)",
        1,
    ),
    (
        "qm_tall_flank",
        ENGINE,
        r#"(randNbr\(300\)\), )700(, "")"#,
        "${1}(__qm_h()-20)${2}",
        1,
    ),
    (
        "qm_tall_order",
        ENGINE,
        r"(if\(dude\.y > [^\n]*\r?\n[ \t]*dude\.targety = )600\b",
        "${1}(__qm_h()-120)",
        1,
    ),
    (
        "qm_tall_hazards",
        "includes/infantryHazards.lua",
        r"\b(cy <= |cy>|lo, hi = 10, )710\b",
        "${1}(__qm_h()-10)",
        3,
    ),
    (
        "qm_tall_traffic",
        "includes/vehicleTraffic.lua",
        r"\b(around > )675\b",
        "${1}(__qm_h()-45)",
        1,
    ),
    (
        "qm_tall_pioneers",
        "includes/pionier.lua",
        r"(math\.min\(|\bcy < )(675|700)\b",
        "${1}(__qm_h()-720+${2})",
        3,
    ),
    (
        "qm_tall_tactics",
        "includes/campaignTactics.lua",
        r"(\bp\.y>)705\b",
        "${1}(__qm_h()-15)",
        1,
    ),
    (
        "qm_tall_parked",
        ENGINE,
        r"(\.y[ \t]*=)[ \t]*10000\b",
        "${1} (__qm_h()+9280)",
        53,
    ),
    (
        "qm_tall_parked_ai",
        AI,
        r"(\.y[ \t]*=)[ \t]*10000\b",
        "${1} (__qm_h()+9280)",
        1,
    ),
    (
        "qm_tall_comes",
        ENGINE,
        r"\brandNbr\(720\)",
        "__qm_y(720)",
        39,
    ),
    (
        "qm_tall_comes_mnb2",
        MNB2,
        r"\brandNbr\(720\)",
        "__qm_y(720)",
        19,
    ),
    (
        "qm_tall_comes_bc",
        BC,
        r"(\.(?:y|targety)[ \t]*=[ \t]*|(?:spawnAxisTroops|germanArtyPrefire|create\w+)\([^\n]*?,[ \t]*)randNbr\(720\)",
        "${1}__qm_y(720)",
        17,
    ),
    (
        "qm_tall_comes_ai",
        AI,
        r"(\.(?:y|targety)[ \t]*=[ \t]*|(?:spawnAxisTroops|create\w+)\([^\n]*?,[ \t]*)randNbr\(720\)",
        "${1}__qm_y(720)",
        2,
    ),
    ("qm_tall_vehicles", ENGINE, COMES, "${1}__qm_y(${2})", 55),
    ("qm_tall_vehicles_mnb2", MNB2, COMES, "${1}__qm_y(${2})", 12),
    ("qm_tall_vehicles_ai", AI, COMES, "${1}__qm_y(${2})", 2),
    (
        "qm_tall_front",
        ENGINE,
        r"(\w+Front(?:Line)?\(\)(?: \+ 1000)?, )randNbr\(500\)(\+1[02]0)",
        "${1}__qm_y(500)${2}",
        2,
    ),
    (
        "qm_tall_front_mnb2",
        MNB2,
        r"(\w+Front(?:Line)?\(\)(?: \+ 1000)?, )randNbr\(500\)(\+1[02]0)",
        "${1}__qm_y(500)${2}",
        5,
    ),
    (
        "qm_tall_front_bc",
        BC,
        r"(\w+Front(?:Line)?\(\)(?: \+ 1000)?, )randNbr\(500\)(\+1[02]0)",
        "${1}__qm_y(500)${2}",
        1,
    ),
    (
        "qm_tall_lines",
        DRAW,
        r"(love\.graphics\.draw\((missionLine|germanLine), ([\w.]+)\))",
        "${1} if __qm_line then __qm_line(${2}, ${3}) end",
        4,
    ),
    (
        "qm_tall_front_sound",
        ENGINE,
        r#"ambiantScale\(alliedFrontLine\(\), 360\)"#,
        r#"ambiantScale(alliedFrontLine(), __qm_mid())"#,
        3,
    ),
    (
        "qm_tall_front_sound_drops",
        "includes/particlesSystem.lua",
        r#"ambiantScale\(alliedFrontLine\(\), 360\)"#,
        r#"ambiantScale(alliedFrontLine(), __qm_mid())"#,
        4,
    ),
    (
        "qm_tall_smoke",
        ENGINE,
        r#"germanSmokePrefire\((alliedFrontLine\(\)[+-]300), 360\)"#,
        r#"germanSmokePrefire(${1}, __qm_mid())"#,
        3,
    ),
    (
        "qm_tall_smoke_mnb2",
        MNB2,
        r#"germanSmokePrefire\((alliedFrontLine\(\)[+-]300), 360\)"#,
        r#"germanSmokePrefire(${1}, __qm_mid())"#,
        1,
    ),
    (
        "qm_tall_fj",
        ENGINE,
        r#"fjDrop\((alliedFrontLine\(\)[^,\n]*),[ \t]*(3[0-9]{2})\)"#,
        r#"fjDrop(${1}, __qm_mid()-360+${2})"#,
        2,
    ),
    (
        "qm_tall_fj_mnb2",
        MNB2,
        r#"fjDrop\((alliedFrontLine\(\)[^,\n]*),[ \t]*(3[0-9]{2})\)"#,
        r#"fjDrop(${1}, __qm_mid()-360+${2})"#,
        1,
    ),
    (
        "qm_tall_ground",
        ENGINE,
        r#"local hgY = 220 \+ randNbr\(300\)"#,
        r#"local hgY = __qm_ground(player.deployedTroops[convertedId(specID)])"#,
        1,
    ),
    (
        "qm_tall_ground_edge",
        ENGINE,
        r#"\b(hgY (?:>|=) )520\b"#,
        r#"${1}(__qm_h()-200)"#,
        2,
    ),
    (
        "qm_tall_jet_dust",
        ENGINE,
        r#"\b400 - randNbr\(100\) , ticle"#,
        r#"(__qm_h() == 720 and 0 or ticle.y) + 400 - randNbr(100) , ticle"#,
        1,
    ),
    (
        "qm_tall_trench_comes",
        "includes/trench.lua",
        r#"\brandNbr\((720|700)\)((?:\+10)?)"#,
        r#"__qm_y(${1})${2}"#,
        29,
    ),
    (
        "qm_tall_trench_guns",
        "includes/trench.lua",
        r#"(tempy = )randNbr\(500\)(\+100)"#,
        r#"${1}__qm_y(500)${2}"#,
        1,
    ),
    (
        "qm_tall_trench_fire",
        "includes/trench.lua",
        r#"(german(?:Smoke|Arty)Prefire\([^\n]*\.trenchHome, )360\)"#,
        r#"${1}__qm_mid())"#,
        2,
    ),
    (
        "qm_tall_trench_team",
        "includes/trenchDeck.lua",
        r#"(spawnAxisTroops\(12000,)randNbr\(700\)"#,
        r#"${1}__qm_y(700)"#,
        1,
    ),
    (
        "qm_tall_trench_sites",
        "includes/trenchDeck.lua",
        r#"ipairs\(\{360,135,585\}\)"#,
        r#"ipairs(__qm_rows())"#,
        1,
    ),
    (
        "qm_tall_trench_lane",
        "includes/trenchCommander.lua",
        r#"math\.floor\(y/240\)"#,
        r#"math.floor(y*3/__qm_h())"#,
        1,
    ),
    (
        "qm_tall_trench_lanes",
        "includes/trenchCommander.lua",
        r#"\b(weak|strong)\*240-120"#,
        r#"(${1}*240-120)*__qm_h()/720"#,
        2,
    ),
    (
        "qm_tall_trench_edge",
        "includes/trenchCommander.lua",
        r#"\by<=700 then"#,
        r#"y<=__qm_h()-20 then"#,
        1,
    ),
];

/// The hooks the loaded mods ask for.
pub fn build_camera_patches(mods: &[ModMeta]) -> Vec<Patch> {
    let lists = |f: &str| mods.iter().any(|m| m.features.contains(f));
    let tall = lists(TALL_MAPS_FEATURE);
    let camera = tall || lists(CAMERA_FEATURE);
    let sites = CAMERA.iter().filter(|_| camera);
    sites
        .chain(TALL.iter().filter(|_| tall))
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                if id.starts_with("qm_tall") {
                    "QuarterMaster Tall maps: a battle uses the map's whole height"
                } else {
                    "QuarterMaster Camera: the screen and the map kept apart"
                },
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
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Every rule matches the game's code the times it should, and no limit at the bottom edge
    /// of the game's map is left in a battle's files.
    #[test]
    fn the_rules_find_the_games_limits() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_camera_patches(&[ModMeta::default()]).is_empty());
        let camera_only = ModMeta {
            features: [CAMERA_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        assert_eq!(build_camera_patches(&[camera_only]).len(), CAMERA.len());
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [TALL_MAPS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let mut files: BTreeMap<&str, String> = BTreeMap::new();
        let mut wrong = Vec::new();
        for (p, (id, target, _, _, times)) in build_camera_patches(&[meta])
            .iter()
            .zip(CAMERA.iter().chain(TALL))
        {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let text = files.entry(target).or_insert_with(|| {
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned()
            });
            let mut rope = crop::Rope::from(text.as_str());
            let found = p
                .apply(target, &mut rope, Path::new("test"))
                .map(|e| e.matched_count)
                .unwrap_or(0);
            if found != *times {
                wrong.push(format!("{id}: {found}, not {times}"));
            }
            *text = rope.to_string();
        }
        assert!(wrong.is_empty(), "{}", wrong.join("; "));
        let limit = regex::Regex::new(r"[a-z]*y[ \t]*[<>]=?[ \t]*7[012][0-9]\b").unwrap();
        for (file, text) in &files {
            if *file != DRAW {
                // sy is where something is on the screen, whatever the map.
                let left = limit
                    .find_iter(text)
                    .find(|m| !m.as_str().starts_with("sy"));
                assert!(left.is_none(), "{file}: {left:?}");
            }
        }
    }
}
