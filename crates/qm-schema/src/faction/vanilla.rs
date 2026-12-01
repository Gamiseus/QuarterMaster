//! What Mud and Blood v0.5.3b has that a faction can take over. Read from the decompiled game
//! sources; regenerate after a game update. `schemas/faction.schema.json` repeats these lists for
//! editors, and a test keeps the two in step.

use super::Side;

/// Frames every soldier variant has.
const COMMON_FRAMES: &[&str] = &[
    "idle",
    "aim",
    "fire",
    "parry",
    "pinned",
    "pinCover",
    "call",
    "observe",
    "dead",
    "proneAim",
    "proneFire",
    "unjam1",
    "unjam2",
    "attack1",
    "attack2",
    "attack3",
    "attack4",
    "fragThrow1",
    "fragThrow2",
    "fragThrow3",
    "faustToss",
    "reload1",
    "reload2",
    "reload3",
    "reload4",
    "reload5",
    "reload6",
    "reload7",
    "reload8",
    "reload9",
    "reload10",
    "buringMan1",
    "buringMan2",
    "buringMan3",
    "buringMan4",
];

/// Allied variants that fire bazookas and talk on the radio.
const ALLIED_EXTRA: &[&str] = &[
    "analyze",
    "brief",
    "bazooka",
    "bazooka1",
    "bazooka2",
    "bazooka3",
    "bazookaFired",
    "faustFired",
];

const FLARE_MORTAR: &[&str] = &[
    "flare1", "flare2", "flare3", "flare4", "flare5", "flare6", "flare7", "mortar1", "mortar2",
    "mortar3", "mortar4",
];

const AXIS_EXTRA: &[&str] = &["bazooka1", "bazooka2", "bazooka3"];

/// Unit variants of a side as `(schema name, vanilla unit tag)`.
pub fn variants(side: Side) -> &'static [(&'static str, &'static str)] {
    match side {
        Side::Allied => &[
            ("base", "allied"),
            ("sarge", "sarge"),
            ("para", "para"),
            ("french", "french"),
        ],
        Side::Axis => &[("base", "axis"), ("officer", "officer"), ("volks", "volks")],
    }
}

/// Every variant name of either side.
pub const ALL_VARIANTS: &[&str] = &["base", "sarge", "para", "french", "officer", "volks"];

/// The vanilla unit tag for a variant, or `None` if the side has no such variant.
pub fn variant_tag(side: Side, variant: &str) -> Option<&'static str> {
    variants(side)
        .iter()
        .find(|(v, _)| *v == variant)
        .map(|(_, t)| *t)
}

/// The frames a variant has in vanilla, in a stable order.
pub fn frames(side: Side, variant: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    match (side, variant) {
        // The sergeant has no burnt corpse, flare or mortar frames, but can smoke.
        (Side::Allied, "sarge") => {
            out.extend(COMMON_FRAMES);
            out.extend(ALLIED_EXTRA);
            out.extend(["smoking1", "smoking2"]);
        }
        (Side::Allied, _) => {
            out.extend(COMMON_FRAMES);
            out.push("deadBBQ");
            out.extend(ALLIED_EXTRA);
            out.extend(FLARE_MORTAR);
        }
        (Side::Axis, v) => {
            out.extend(COMMON_FRAMES);
            out.push("deadBBQ");
            out.extend(AXIS_EXTRA);
            out.extend(FLARE_MORTAR);
            if v != "base" {
                out.push("jagerMove");
            }
        }
    }
    out
}

/// Every frame name any variant has.
pub fn all_frames() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for side in [Side::Allied, Side::Axis] {
        for (v, _) in variants(side) {
            for f in frames(side, v) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    out
}

/// The game's 21 perks in order (perk 1 is slugger), by the names a mod uses for them.
pub const GAME_PERKS: &[&str] = &[
    "slugger",
    "collector",
    "recon",
    "inglorious_basterd",
    "avenger",
    "mentor",
    "supply_enthusiast",
    "golden_boy",
    "mud_for_blood",
    "liaison_officer",
    "combat_pioneer",
    "psyko",
    "village_burner",
    "shell_shocked",
    "line_backer",
    "oathkeeper",
    "no_mercy",
    "raider",
    "unshaken",
    "eye_for_an_eye",
    "gunfighter",
];

/// A game perk's number (1 to 21).
pub fn game_perk(name: &str) -> Option<u32> {
    GAME_PERKS
        .iter()
        .position(|p| *p == name)
        .map(|i| i as u32 + 1)
}

/// The game's 34 commander abilities in order (ability 1 is reinforcements), by the names a
/// mod uses for them.
pub const GAME_ABILITIES: &[&str] = &[
    "reinforcements",
    "spirit_of_the_29th",
    "strategic_bombing",
    "sherman",
    "mortars",
    "greyhound",
    "supply_drop",
    "spotter_plane",
    "precision_strike",
    "tactical_advantage",
    "flanking",
    "westpointer",
    "informant",
    "smoke_screen",
    "wp_barrage",
    "lets_go",
    "anti_tank_support",
    "airburst",
    "ranger_training",
    "dismiss",
    "ambulance",
    "m10",
    "p38",
    "p47",
    "meat_grinder",
    "ht105",
    "french_resistance",
    "para_drop",
    "take_charge",
    "land_mattress",
    "howitzer",
    "big_red_one",
    "churchill",
    "scrounger",
];

/// A game ability's number (1 to 34).
pub fn game_ability(name: &str) -> Option<u32> {
    GAME_ABILITIES
        .iter()
        .position(|p| *p == name)
        .map(|i| i as u32 + 1)
}

/// What an ability's numbers grow by for each rarity tier above the first.
pub const ABILITY_PER_RARITY: &[&str] = &["shots", "minutes", "cooldown", "time"];

/// The game's 74 battle conditions in order (condition 1 is violence_of_action), by the names
/// a mod uses for them (their titles in lower case).
pub const GAME_CONDITIONS: &[&str] = &[
    "violence_of_action",
    "uphill_battle",
    "highground",
    "rainy_day",
    "open_warfare",
    "barrage",
    "replacements",
    "dug_in",
    "pinch_maneuver",
    "warm_meal",
    "k_rations",
    "cold_day",
    "heavy_clouds",
    "surprise_attack",
    "stray_cat",
    "day_of_defeat",
    "hail_mary",
    "tactical_opportunity",
    "eastern_front_veterans",
    "failing_industry",
    "new_gear",
    "well_rested",
    "known_ground",
    "hasty_prep",
    "reinforced_positions",
    "scattered_positions",
    "air_superiority",
    "last_of_the_luftwaffe",
    "on_site_acquisition",
    "pin_up",
    "deadly_overwatch",
    "motorized_infantry",
    "eyes_in_the_sky",
    "iron_wall",
    "rough_times",
    "fresh_run",
    "industrialism",
    "voluntold",
    "standardization",
    "wirecutters",
    "good_coffee",
    "forced_march",
    "no_mans_land",
    "achtung_minen",
    "old_maps",
    "new_maps",
    "sickness",
    "panzer_grenadier",
    "gerhardts_pressure",
    "earned_trust",
    "hard_case",
    "master_sniper",
    "drop_zone",
    "compromised_lines",
    "night_op",
    "the_crucible",
    "h_hour",
    "fight_of_the_titans",
    "tank_hunters",
    "gravy_train",
    "secondary_duties",
    "no_brief",
    "butter_bar",
    "rat_nest",
    "partisan",
    "link_up",
    "maverick",
    "tiger_hunt",
    "tip_of_the_spear",
    "rear_echellon",
    "boys_club",
    "killzones",
    "a_bridge_too_far",
    "vultures_nest",
];

/// A game condition's number (1 to 74).
pub fn game_condition(name: &str) -> Option<u32> {
    GAME_CONDITIONS
        .iter()
        .position(|p| *p == name)
        .map(|i| i as u32 + 1)
}

/// Where a battle condition puts its loot and calls in its ordnance.
pub const CONDITION_PLACES: &[&str] = &["start", "front", "enemy", "anywhere"];

/// The 12 class slots, with the localisation string that holds each one's mouse-over text.
pub const SPECS: &[(&str, &str)] = &[
    ("rifle", "mouseOverRifleSpec"),
    ("light", "mouseOverLightSpec"),
    ("gunner", "mouseOverGunnerSpec"),
    ("medic", "mouseOverMedicSpec"),
    ("comms", "mouseOverCommsSpec"),
    ("officer", "mouseOverOfficerSpec"),
    ("engy", "mouseOverEngySpec"),
    ("scout", "mouseOverScoutSpec"),
    ("sniper", "mouseOverSniperSpec"),
    ("commando", "mouseOverCommandoSpec"),
    ("sapper", "mouseOverSapperSpec"),
    ("intel", "mouseOverIntelSpec"),
];

pub fn is_spec(s: &str) -> bool {
    SPECS.iter().any(|(k, _)| *k == s)
}

/// Every weapon `weaponCreator` builds, with how many places in vanilla check for that exact tag
/// (`dude.weapon.tag == "k98"` and the like). A `spawn_swap` of a tag stops those checks matching.
pub const WEAPONS: &[(&str, usize)] = &[
    ("m1", 3),
    ("g98", 0),
    ("k98", 14),
    ("springfield", 3),
    ("boysRifle", 2),
    ("pz39", 1),
    ("g33", 0),
    ("mas36", 0),
    ("m1Carbine", 0),
    ("matchGarand", 1),
    ("m1941", 0),
    ("t20", 1),
    ("t22", 1),
    ("scopedK98", 0),
    ("1917", 0),
    ("scopedGarand", 0),
    ("scopedSpringfield", 2),
    ("scopedEnfield", 0),
    ("g43", 0),
    ("scopedG43", 0),
    ("svt40", 0),
    ("vg15", 0),
    ("m1CarbinePara", 0),
    ("m2Carbine", 0),
    ("m2CarbineA1", 0),
    ("bren", 0),
    ("chauchat", 0),
    ("zb26", 0),
    ("m1919", 0),
    ("vicker", 0),
    ("mg42", 0),
    ("mg15", 0),
    ("mg34", 0),
    ("tommy", 0),
    ("stenMKVI", 1),
    ("sten", 0),
    ("bar", 0),
    ("johnson", 0),
    ("m3", 0),
    ("m38", 0),
    ("mp40", 0),
    ("mp41", 0),
    ("ppsh41", 0),
    ("stg44", 0),
    ("irstg44", 6),
    ("fg42", 0),
    ("shotgun", 9),
    ("slamShotgun", 1),
];

pub fn is_weapon(tag: &str) -> bool {
    WEAPONS.iter().any(|(t, _)| *t == tag)
}

pub fn weapon_checks(tag: &str) -> usize {
    WEAPONS
        .iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, n)| *n)
        .unwrap_or(0)
}

/// Weapons whose firing sound the game picks by tag (`garand1..4`, `springfieldSound1..3`)
/// instead of `weapon.sound`.
pub const TAG_PICKED_SOUNDS: &[&str] = &[
    "m1",
    "matchGarand",
    "t20",
    "t22",
    "springfield",
    "scopedSpringfield",
];

/// Magazine sprites the game can drop on a reload (`addParticle` in particlesSystem.lua). Any
/// other `weapon.magSprite` needs the faction magazine patch.
pub const MAGAZINES: &[&str] = &[
    "genericMag",
    "m3Mag",
    "g43Mag",
    "mg15Mag",
    "ammoBox",
    "ammoPan",
    "barMag",
    "brenMag",
    "tommyMag",
    "m1CarbineMag",
    "mp40Mag",
    "stgMag",
    "ppshMag",
];

pub fn is_magazine(name: &str) -> bool {
    MAGAZINES.contains(&name)
}

/// Random weapon pools the game draws loot and reinforcement guns from, keyed by schema name,
/// with the vanilla function that draws from each.
pub const POOLS: &[(&str, &str)] = &[
    ("allied", "getRandomAlliedGun"),
    ("allied_sniper", "getRandomAlliedSniper"),
    ("grunt", "getRandomGruntGun"),
    ("para", "getRandomParaGun"),
    ("resistance", "getRandomResistanceGun"),
    ("smg", "getRandomSMG"),
    ("axis", "getRandomGermGun"),
    ("axis_crew", "getRandomGermCrewGun"),
];

pub fn is_pool(name: &str) -> bool {
    POOLS.iter().any(|(p, _)| *p == name)
}

/// The game's buffs (`buffer(dude, type)` in urb_engine.lua), which a `[buffs]` entry can start
/// from with `like` and a weapon, skill or class can name.
pub const GAME_BUFFS: &[&str] = &[
    "charge",
    "AP rounds",
    "hold fast",
    "bipod",
    "overwatch",
    "incendiary",
    "care",
    "hawk eye",
    "head shot",
    "flamer",
    "observe",
    "highGround",
    "stealth",
    "camo",
    "rally",
    "tactical",
    "lone wolf",
    "valor",
    "courage",
    "bacon",
    "iron cross",
];

/// A buff's numbers, as `[buffs]` writes them (the game's fields in camelCase).
pub const BUFF_STATS: &[&str] = &[
    "pin_resist",
    "damage_resist",
    "penetration",
    "soft_skin_bonus",
    "burst_bonus",
    "detect_bonus",
    "damage_bonus",
    "incineration",
    "bulk_bonus",
    "heal_bonus",
    "hawk_eye",
    "head_shot",
    "flamer",
    "observing",
    "stealth",
    "reaction_bonus",
    "skill_bonus",
    "move_bonus",
    "extinguish_bonus",
];

/// The game's item lists a `[pools]` entry can change: the pool's name and what it is.
pub const ITEM_POOLS: &[(&str, &str)] = &[
    ("loot", "what a dead enemy drops (lootTable in main.lua)"),
    (
        "ammo_loot",
        "the special ammo a loot_ammo drop becomes (ammoLoot in main.lua)",
    ),
    (
        "supply",
        "what a supply crate holds (supplyLoot in ai.lua and trench.lua)",
    ),
];

pub fn is_item_pool(name: &str) -> bool {
    ITEM_POOLS.iter().any(|(p, _)| *p == name)
}

/// Every loot item name the game's code uses (v0.5.3b).
pub const GAME_ITEMS: &[&str] = &[
    "loot_actionableIntel",
    "loot_alarmKit",
    "loot_ammo",
    "loot_armorPiercing",
    "loot_atGrenade",
    "loot_bangalore",
    "loot_beer",
    "loot_binos",
    "loot_blendkorper",
    "loot_blueSpeedo",
    "loot_boysRifle",
    "loot_brassKnuckles",
    "loot_camo",
    "loot_contactFrag",
    "loot_dagger",
    "loot_detector",
    "loot_extinguisher",
    "loot_flag",
    "loot_fliegerfaust",
    "loot_frag",
    "loot_frangible",
    "loot_highPower",
    "loot_hollowPoint",
    "loot_improvedFaust",
    "loot_incendiary",
    "loot_journal",
    "loot_leuchtPistole",
    "loot_loveLetter",
    "loot_luftwaffle",
    "loot_machined",
    "loot_magnum",
    "loot_match",
    "loot_medKit",
    "loot_medPack",
    "loot_medal",
    "loot_molotov",
    "loot_net",
    "loot_notched",
    "loot_observationKit",
    "loot_panzerChocolate",
    "loot_panzerFaust",
    "loot_pz39",
    "loot_ration",
    "loot_shovel",
    "loot_shrek",
    "loot_shrekAmmo",
    "loot_silverWare",
    "loot_smoke",
    "loot_sock",
    "loot_supplyBox",
    "loot_teddyBear",
    "loot_toolBox",
    "loot_tracer",
    "loot_umbrella",
    "loot_whistle",
    "loot_xmasTree",
];

/// A loot item the game knows: one of its item names, or `side_<weapon tag>` (a gun as loot).
pub fn is_game_item(name: &str) -> bool {
    GAME_ITEMS.contains(&name) || name.strip_prefix("side_").is_some_and(is_weapon)
}

/// Vehicles and towed guns each side spawns (from the `spawn*` functions' `faction` field).
pub fn vehicles(side: Side) -> &'static [&'static str] {
    match side {
        Side::Allied => &[
            "sherman",
            "stuart",
            "churchill",
            "m10",
            "m20",
            "m5",
            "greyHound",
            "jeep",
            "deuce",
            "weasel",
            "weaselBoxed",
            "halfTrack",
            "ambulance",
            "howitzer",
            "landMattress",
            "bofor",
            "m2hb",
            "clownCar",
        ],
        Side::Axis => &[
            "panzer4",
            "panther",
            "tiger",
            "stug",
            "flakPanzer",
            "wespe",
            "puma",
            "sdkfz",
            "sdkfz2",
            "sdkfz2Boxed",
            "sdkfz222",
            "opel",
            "kubel",
            "benz",
            "bike",
            "horseCart",
            "goliath",
            "r35",
            "nebel",
            "flak30",
            "flak38",
            "germHowitzer",
            "pak36",
            "pak38",
            "pak88",
            "zb60",
            "armoredCannon",
            "brestCannon",
        ],
    }
}

/// A vehicle's numbers a mod can set (`stats`, `scale`): the snake_case name, the game's field
/// set by the vehicle's spawn function, and what it does.
pub const VEHICLE_STATS: &[(&str, &str, &str)] = &[
    ("health", "health", "Hit points; max_health follows unless set."),
    ("max_health", "maxHealth", "Hit points when repaired to full."),
    ("armor", "armor", "1: soft-skinned (rifle fire can kill the crew); 2: armoured (only anti-tank weapons hurt it)."),
    ("speed", "speed", "Top speed."),
    ("pivot_speed", "pivotSpeed", "How fast the hull turns."),
    ("turret_speed", "turretSpeed", "How fast the turret turns."),
    ("turret_fov", "turretFOV", "How wide the turret looks for targets, in degrees."),
    ("vehicle_fov", "vehicleFOV", "How wide the hull looks for targets, in degrees."),
    ("detect_range", "detectRange", "How far it sees."),
    ("skill", "skill", "The crew's aim."),
    ("morale", "morale", "The crew's morale."),
    ("max_morale", "maxMorale", "The crew's highest morale."),
    ("reload_time", "reloadTime", "Seconds between main gun shots."),
    ("at_dam", "atDam", "Main gun damage against vehicles (game: 75; 125 Sherman and Churchill; 150 Tiger and Panther; 175 M10, M5 and Pak 88)."),
    ("cannon_ammo", "cannonAmmo", "Main gun rounds."),
    ("coax_damage", "coaxDamage", "Machine-gun damage."),
    ("coax_max_burst", "coaxMaxBurst", "Rounds in a machine-gun burst."),
    ("coax_max_burst_timer", "coaxMaxBurstTimer", "Seconds between machine-gun rounds."),
    ("coax_current_ammo", "coaxCurrentAmmo", "Machine-gun rounds loaded."),
    ("coax_max_ammo", "coaxMaxAmmo", "Machine-gun rounds carried."),
    ("second_turret_damage", "secondTurretDamage", "Second gun damage, on vehicles that have one."),
    ("second_turret_max_burst", "secondTurretMaxBurst", "Rounds in a second-gun burst."),
    ("rockets", "rockets", "Rockets loaded, on rocket launchers."),
    ("max_rockets", "maxRockets", "Rockets in a full load."),
    ("rockets_rof", "rocketsROF", "Seconds between rockets."),
    ("operational_timer", "operationalTimer", "Seconds it stays before it leaves (999: it stays)."),
    ("no_fire_timer", "noFireTimer", "Seconds after it arrives before it may fire."),
    ("max_passengers", "maxPassengers", "Soldiers it carries."),
    ("smoke", "smoke", "Smoke grenades it can pop."),
    ("extinguisher", "extinguisher", "Fire extinguishers."),
];

pub fn is_vehicle_stat(name: &str) -> bool {
    VEHICLE_STATS.iter().any(|(n, _, _)| *n == name)
}

/// Every vehicle the game spawns with a function of its own: (tag, function, takes x and y).
pub const VEHICLE_SPAWNS: &[(&str, &str, bool)] = &[
    ("sherman", "spawnSherman", false),
    ("stuart", "spawnStuart", false),
    ("churchill", "spawnChurchill", false),
    ("m10", "spawnM10", false),
    ("m20", "spawnM20", false),
    ("m5", "spawnM5", false),
    ("greyHound", "spawnGreyHound", false),
    ("jeep", "spawnJeep", false),
    ("deuce", "spawnDeuce", false),
    ("weasel", "spawnWeasel", false),
    ("halfTrack", "spawnHalfTrack", false),
    ("ambulance", "spawnAmbulance", false),
    ("howitzer", "spawnHowitzer", false),
    ("landMattress", "spawnLandMattress", false),
    ("clownCar", "spawnClownCar", false),
    ("bofor", "createMNB2Bofor", true),
    ("m2hb", "createMNB2Fifty", true),
    ("panzer4", "spawnPanzer", false),
    ("panther", "spawnPanther", false),
    ("tiger", "spawnTiger", false),
    ("stug", "spawnStug", false),
    ("flakPanzer", "spawnFlakPanzer", false),
    ("wespe", "spawnWespe", false),
    ("puma", "spawnPuma", false),
    ("sdkfz", "spawnSdkfz", false),
    ("sdkfz2", "spawnSDKFZ2", false),
    ("sdkfz222", "spawnSdkfz222", false),
    ("opel", "spawnOpel", false),
    ("kubel", "spawnKubel", false),
    ("benz", "spawnBenz", false),
    ("bike", "spawnBike", false),
    ("horseCart", "spawnHorseCart", false),
    ("goliath", "spawnGoliath", false),
    ("nebel", "spawnNebel", false),
    ("flak30", "spawnFlak30", false),
    ("flak38", "spawnFlak38", false),
    ("germHowitzer", "spawnGermHowitzer", false),
    ("pak36", "spawnPak36", false),
    ("pak38", "spawnPak38", false),
    ("pak88", "spawnPak88", false),
    ("zb60", "spawnZB60", false),
    ("r35", "spawnR35", true),
    ("armoredCannon", "spawnArmoredCannon", true),
    ("brestCannon", "spawnBrestCannon", true),
];

/// A vehicle's spawn function and whether it takes x and y.
pub fn vehicle_spawn(tag: &str) -> Option<(&'static str, bool)> {
    VEHICLE_SPAWNS
        .iter()
        .find(|(t, _, _)| *t == tag)
        .map(|(_, f, xy)| (*f, *xy))
}

/// The side a vehicle belongs to.
pub fn vehicle_side(tag: &str) -> Option<Side> {
    [Side::Allied, Side::Axis]
        .into_iter()
        .find(|s| vehicles(*s).contains(&tag))
}

/// Vehicles whose direct anti-tank hits glance off, and how often (percent), in the game.
pub const GAME_DEFLECT: &[(&str, f64)] = &[("tiger", 50.0), ("churchill", 50.0)];

/// The function that spawns an Allied vehicle, for giving it faction call signs.
pub const VEHICLE_SPAWNERS: &[(&str, &str)] = &[
    ("sherman", "spawnSherman"),
    ("stuart", "spawnStuart"),
    ("churchill", "spawnChurchill"),
    ("m10", "spawnM10"),
    ("m20", "spawnM20"),
    ("m5", "spawnM5"),
    ("greyHound", "spawnGreyHound"),
    ("jeep", "spawnJeep"),
    ("deuce", "spawnDeuce"),
    ("weasel", "spawnWeasel"),
    ("halfTrack", "spawnHalfTrack"),
    ("ambulance", "spawnAmbulance"),
    ("howitzer", "spawnHowitzer"),
    ("landMattress", "spawnLandMattress"),
    ("bofor", "createMNB2Bofor"),
    ("m2hb", "createMNB2Fifty"),
    ("clownCar", "spawnClownCar"),
];

pub fn vehicle_spawner(tag: &str) -> Option<&'static str> {
    VEHICLE_SPAWNERS
        .iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, f)| *f)
}

/// Voice line folders under `sounds/vo/` that belong to a side.
pub fn voice_dirs(side: Side) -> &'static [&'static str] {
    match side {
        Side::Allied => &["allied", "frenchies"],
        Side::Axis => &["axis"],
    }
}

/// Named sprite parts a vehicle reskin can set, as `(schema key, global suffix)`.
/// The game global is the vehicle tag followed by the suffix (`shermanBody`, `sherman_husk`).
pub const VEHICLE_PARTS: &[(&str, &str)] = &[
    ("body", "Body"),
    ("turret", "Turret"),
    ("driver", "Driver"),
    ("gunner", "Gunner"),
    ("icon", "Icon"),
    ("husk", "_husk"),
];

/// One of the game's grenades an `[[ordnance]]` reskin can change: the images it is drawn
/// with and the text its loot shows, as game globals. A grenade that flies as its loot image
/// has the same global for both.
#[derive(Debug, Clone, Copy)]
pub struct GameGrenade {
    pub key: &'static str,
    pub what: &'static str,
    /// Drawn in the air.
    pub thrown: &'static str,
    /// Drawn on a soldier who carries it.
    pub pack: Option<&'static str>,
    /// Drawn on the ground as loot.
    pub loot: Option<&'static str>,
    /// Shown over the loot.
    pub text: Option<&'static str>,
}

pub const GAME_GRENADES: &[GameGrenade] = &[
    GameGrenade {
        key: "frag",
        what: "the Allied frag",
        thrown: "frag",
        pack: None,
        loot: None,
        text: None,
    },
    GameGrenade {
        key: "stick_frag",
        what: "the German stick grenade",
        thrown: "fragVc",
        pack: Some("pack_frag"),
        loot: Some("loot_frag"),
        text: Some("lootText_frag"),
    },
    GameGrenade {
        key: "contact_frag",
        what: "the contact frag",
        thrown: "contactFragPart",
        pack: Some("pack_contactFrag"),
        loot: Some("loot_contactFrag"),
        text: Some("lootText_contactFrag"),
    },
    GameGrenade {
        key: "at_grenade",
        what: "the anti-tank grenade",
        thrown: "loot_atGrenade",
        pack: Some("pack_atGrenade"),
        loot: Some("loot_atGrenade"),
        text: Some("lootText_atGrenade"),
    },
    GameGrenade {
        key: "molotov",
        what: "the molotov",
        thrown: "loot_molotov",
        pack: Some("pack_molotov"),
        loot: Some("loot_molotov"),
        text: Some("lootText_molotov"),
    },
    GameGrenade {
        key: "blendkorper",
        what: "the Blendkorper gas grenade",
        thrown: "loot_blendkorper",
        pack: Some("pack_blendkorper"),
        loot: Some("loot_blendkorper"),
        text: Some("lootText_blendkorper"),
    },
    GameGrenade {
        key: "smoke",
        what: "the smoke grenade",
        thrown: "smokeGrenade",
        pack: Some("pack_smoke"),
        loot: Some("loot_smoke"),
        text: Some("lootText_smoke"),
    },
    GameGrenade {
        key: "rifle_grenade",
        what: "the rifle grenade",
        thrown: "rifleGrenade",
        pack: None,
        loot: None,
        text: None,
    },
];

pub fn game_grenade(key: &str) -> Option<&'static GameGrenade> {
    GAME_GRENADES.iter().find(|g| g.key == key)
}

pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp"];

/// The game's explosions a faction's `[[explosions]]` and `[[ordnance]]` can name, with the
/// tag `createExplosion` knows them by. The same presets are in QuarterMaster's grenade runtime.
pub const EXPLOSION_PRESETS: &[(&str, &str)] = &[
    ("frag", "mineExplosion"),
    ("contact", "contactExplosion"),
    ("at_grenade", "atGrenadeExplosion"),
    ("rifle_grenade", "rifleGrenadeExplosion"),
    ("mortar", "mortarExplosion"),
    ("faust", "faustExplosion"),
    ("artillery", "artyExplosion"),
    ("heavy_mortar", "hvyExplosion"),
    ("bomb", "bombExplosion"),
    ("strafe", "flakExplosion"),
];

/// A preset by its name or by the game's tag: (name, tag).
pub fn explosion_preset(name: &str) -> Option<(&'static str, &'static str)> {
    EXPLOSION_PRESETS
        .iter()
        .find(|(n, t)| *n == name || *t == name)
        .copied()
}
pub const AUDIO_EXTS: &[&str] = &["wav", "ogg", "mp3"];

/// The game's AT rifles (`weapon.class = "atRifle"`).
pub const AT_RIFLES: [&str; 2] = ["boysRifle", "pz39"];

/// The game's SMGs and LMGs (`weapon.class`), from its weaponCreator.
pub const SMGS: [&str; 8] = [
    "tommy", "stenMKVI", "sten", "m3", "m38", "mp40", "mp41", "ppsh41",
];
pub const LMGS: [&str; 10] = [
    "bren", "chauchat", "zb26", "m1919", "vicker", "mg42", "mg15", "mg34", "bar", "johnson",
];

/// The behaviour of a game weapon, as `like` copies it: every property set but `fires` and its two.
pub fn game_behaviour(tag: &str) -> super::WeaponBehaviour {
    use super::{AmmoMode, Casing, CountsAs, Tracer, WhenEmpty};
    let at = AT_RIFLES.contains(&tag);
    let smg = SMGS.contains(&tag);
    let shotgun = tag == "shotgun";
    let sten = tag == "stenMKVI";
    super::WeaponBehaviour {
        ammo: Some(if at {
            AmmoMode::Charges
        } else {
            AmmoMode::Magazine
        }),
        when_empty: Some(if at {
            WhenEmpty::SwitchBack
        } else {
            WhenEmpty::Reload
        }),
        casing: Some(if shotgun {
            Casing::ShotgunShell
        } else if at {
            Casing::BigShell
        } else if smg {
            Casing::SmallShell
        } else {
            Casing::Shell
        }),
        pellets: Some(shotgun),
        tracer: Some(if at { Tracer::Heavy } else { Tracer::Normal }),
        miss_morale: Some(at),
        breaks_trees: Some(at),
        heavy_hits: Some(tag == "boysRifle"),
        vehicle_burst: Some(
            match tag {
                "boysRifle" => "flakExplosion",
                "pz39" => "pzExplosion",
                _ => "none",
            }
            .to_string(),
        ),
        gibs: Some(at),
        armor_hit: Some(at),
        close_range: Some(shotgun),
        suppressed: Some(sten),
        reveal_chance: sten.then_some(5.0),
        counts_as: Some(if smg {
            CountsAs::Smg
        } else if LMGS.contains(&tag) {
            CountsAs::Lmg
        } else {
            CountsAs::Rifle
        }),
        night_sight: Some(tag == "irstg44"),
        fires: None,
        fires_chance: None,
        fires_ammo: None,
        prone: None,
        melee_damage: None,
        melee_skill: None,
        melee_defense: None,
        vehicle_damage: None,
        buff: None,
    }
}

/// The game's ordnance an `[[ordnance]]` entry can stand in for (`replaces`), by name: the kinds
/// that fit, and what it is. Every grenade the game throws (the AI's, and the player's from loot)
/// goes through one throw function each; the same names are in QuarterMaster's grenade runtime.
pub const GAME_ORDNANCE: &[(&str, &[&str], &str)] = &[
    ("frag", &["thrown"], "the frag (each side's own)"),
    (
        "loot_frag",
        &["thrown", "rifle"],
        "a frag picked up as loot",
    ),
    ("contact_frag", &["thrown", "rifle"], "the contact grenade"),
    ("at_grenade", &["thrown", "rifle"], "the AT grenade"),
    ("molotov", &["thrown", "rifle"], "the molotov"),
    ("blendkorper", &["thrown", "rifle"], "the Blendkorper"),
    ("smoke", &["thrown", "rifle"], "the smoke grenade"),
    ("red_smoke", &["thrown", "rifle"], "the red smoke grenade"),
    ("pink_smoke", &["thrown", "rifle"], "the pink smoke grenade"),
    ("grey_smoke", &["thrown", "rifle"], "the grey smoke grenade"),
    (
        "purple_smoke",
        &["thrown", "rifle"],
        "the purple smoke grenade",
    ),
    (
        "yellow_smoke",
        &["thrown", "rifle"],
        "the yellow smoke grenade",
    ),
    ("blue_smoke", &["thrown", "rifle"], "the blue smoke grenade"),
    ("flare", &["thrown", "rifle"], "the flare"),
    ("kitchen_sink", &["thrown", "rifle"], "the kitchen sink"),
    ("rifle_grenade", &["rifle"], "the rifle grenade"),
    ("mortar", &["mortar"], "the mortar rounds"),
    ("artillery", &["artillery"], "the artillery barrages"),
    ("bombing", &["airstrike"], "the bombing runs"),
    ("strafing", &["airstrike"], "the strafing runs"),
    ("supply_drop", &["drop"], "the supply crates"),
];

/// The game's own grenade effects an ordnance's `explosion` can name: what its smoke grenades,
/// molotov and Blendkorper set off where they land.
pub const GAME_EFFECTS: &[&str] = &[
    "smoke",
    "red_smoke",
    "pink_smoke",
    "grey_smoke",
    "purple_smoke",
    "yellow_smoke",
    "blue_smoke",
    "molotov",
    "blendkorper",
];
