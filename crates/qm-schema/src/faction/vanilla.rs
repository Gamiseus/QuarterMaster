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
            // First Div: riflemen the AI leads (troops off a truck, reinforcements in some
            // modes). The game has no art for them and draws them with the sergeant's files.
            ("grunt", "grunt"),
            // A tank's crew who abandon it: the game makes them First Div riflemen (createGrunt),
            // and QuarterMaster marks them (soldier.qmUnit). Not a tag of the game's: each frame
            // they lack is the grunt's.
            ("tank_crew", "tank_crew"),
        ],
        Side::Axis => &[
            ("base", "axis"),
            ("officer", "officer"),
            ("volks", "volks"),
            ("ss", "ss"),
            ("fj", "fj"),
            ("feld", "feld"),
            ("luft", "luft"),
            ("jager", "jager"),
            ("vg", "vg"),
            // Crews who bail out of a vehicle.
            ("crew", "crew"),
            // Brandenburgers.
            ("frie", "frie"),
        ],
    }
}

/// Every variant name of either side.
pub const ALL_VARIANTS: &[&str] = &[
    "base",
    "sarge",
    "para",
    "french",
    "grunt",
    "tank_crew",
    "officer",
    "volks",
    "ss",
    "fj",
    "feld",
    "luft",
    "jager",
    "vg",
    "crew",
    "frie",
];

/// Units added in QuarterMaster 2.4.0: a faction that names one needs `faction_unit_tags`.
pub const UNITS_2_4_0: &[&str] = &[
    "grunt", "ss", "fj", "feld", "luft", "jager", "vg", "crew", "frie",
];

/// The feature a mod lists for the crews' marks, `tank_crew` and the `bailout` frame.
pub const CREWS_FEATURE: &str = "crews";

/// Units added with the crews (`crews`): a faction that names one needs that feature.
pub const CREW_UNITS: &[&str] = &["tank_crew"];

/// A unit that is not one of the game's tags, and the unit whose frames it falls back to.
pub fn fallback_unit(side: Side, variant: &str) -> Option<&'static str> {
    match (side, variant) {
        (Side::Allied, "tank_crew") => Some("grunt"),
        _ => None,
    }
}

/// The game's unit tag a soldier of this unit is made with: None for a unit the game has no tag
/// for (`tank_crew`, a mark on soldiers the game makes as another unit).
pub fn spawn_tag(side: Side, variant: &str) -> Option<&'static str> {
    if fallback_unit(side, variant).is_some() {
        return None;
    }
    variant_tag(side, variant)
}

/// The units a soldier can be made as, by schema name.
pub fn spawn_units(side: Side) -> Vec<&'static str> {
    variants(side)
        .iter()
        .filter(|(v, _)| fallback_unit(side, v).is_none())
        .map(|(v, _)| *v)
        .collect()
}

/// Frames any unit may have that the game draws none of: `bailout`, a crewman climbing out of
/// his vehicle (drawn for a moment as he leaves it; his frame of the moment where a unit has
/// none). Needs `crews`.
pub const EXTRA_FRAMES: &[&str] = &["bailout"];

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
        // The sergeant and the AI-led riflemen have no burnt corpse, flare or mortar frames,
        // but can smoke.
        (Side::Allied, "sarge" | "grunt" | "tank_crew") => {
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
            // Only a Jäger is drawn with it (running, rifle slung), but these load one.
            if matches!(v, "officer" | "volks" | "jager" | "vg" | "crew") {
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

/// The game's 35 commander abilities in order (ability 1 is reinforcements), by the names a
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
    "priest",
];

/// A game ability's number (1 to 35).
pub fn game_ability(name: &str) -> Option<u32> {
    GAME_ABILITIES
        .iter()
        .position(|p| *p == name)
        .map(|i| i as u32 + 1)
}

/// The game's abilities spent before a battle, on a new draw: their buttons in one do nothing.
pub const BRIEFING_ABILITIES: &[&str] = &["tactical_advantage", "westpointer"];

/// What an ability's numbers grow by for each rarity tier above the first.
pub const ABILITY_PER_RARITY: &[&str] = &[
    "shots", "minutes", "cooldown", "time", "reveal", "heal", "soldiers",
];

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

/// The Campaign's sectors, as the game splits its steps (`sectorTell2`, `zoneNbrTell`,
/// `generateBiome`; `sectorTell` leaves the Magdeburg corridor out): name, first
/// step, last step (none: every step after). A sector's number is its place here, from 1.
pub const SECTORS: &[(&str, u32, Option<u32>)] = &[
    ("omaha_beach", 1, Some(1)),
    ("aure_valley", 2, Some(4)),
    ("hedgerows", 5, Some(24)),
    ("st_lo", 25, Some(47)),
    ("vire", 48, Some(61)),
    ("operation_luttich", 62, Some(67)),
    ("outskirts_of_brest", 68, Some(84)),
    ("brest_fortress", 85, Some(104)),
    ("siegfried_line", 105, Some(107)),
    ("aachen", 108, Some(136)),
    ("hurtgen_forest", 137, Some(162)),
    ("rhine", 163, Some(184)),
    ("ardenne", 185, Some(215)),
    ("roer", 216, Some(231)),
    ("cologne_plain", 232, Some(261)),
    ("munchen_gladbach", 262, Some(267)),
    ("heart_of_germany", 268, Some(299)),
    ("magdeburg_corridor", 300, Some(319)),
    ("elbe_river", 320, Some(332)),
    ("berlin", 333, None),
];

/// The game modes by the names `QM.Mode.name()` gives: the Campaign, Mazocore (game type 0
/// with `player.mazocore`) and Classic's sub-games (`player.mnb2SubGame`, set by the deploy
/// buttons in `urb_engine.lua`). A special event is `event:<name>`; `event` in a `where` block
/// stands for every one.
pub const MODES: &[&str] = &[
    "campaign",
    "mazocore",
    "classic",
    "hasty",
    "close_protection",
    "special_operation",
    "proper_planning",
    "last_stand",
    "airborne_challenge",
    "trench",
    "rush",
    "event",
];

/// A sector's number (its place in [`SECTORS`], from 1) by its name.
pub fn sector_number(name: &str) -> Option<u32> {
    SECTORS
        .iter()
        .position(|s| s.0 == name)
        .map(|i| i as u32 + 1)
}

/// Where a battle condition puts its loot and calls in its ordnance.
/// The game's map builders (`generateBiome`, `mapBuild.lua`): name, its function, and the
/// first step of the Campaign the game builds with it.
pub const MAP_BUILDERS: &[(&str, &str, u32)] = &[
    ("beach", "createBeach", 1),
    ("swamp", "createSwamp", 2),
    ("hedgerow", "createHedgerow", 5),
    ("town", "createTown", 25),
    ("ruined", "createRuined", 48),
    ("mortain", "createMortain", 62),
    ("rural_brest", "createRuralBrest", 68),
    ("new_brest", "createNewBrest", 85),
    ("aachen", "createAachen", 108),
    ("forest", "createForest", 137),
    ("rhine", "createRhine", 163),
    ("ardenne", "createArdenne", 185),
    ("roer", "createRoer", 216),
    ("cologne", "createCologne", 232),
    ("heart_of_germany", "createHeartOfGermany", 268),
    ("magdeburg", "createMagdeburg", 300),
];

/// A map builder by its name.
pub fn map_builder(name: &str) -> Option<(&'static str, &'static str, u32)> {
    MAP_BUILDERS.iter().find(|b| b.0 == name).copied()
}

/// The game's battle-condition numbers (`player.bcMod*`) a condition's `bc_mods` sets:
/// `(name, field, flag, what it does)`. A flag is 1 (on) or 0; every one is 0 after `bcReset`.
pub const BC_MODS: &[(&str, &str, bool, &str)] = &[
    ("allies_speed", "bcModAlliesSpeed", false, "Added to the move speed of the player's soldiers (85 for most, less the weapon's bulk)."),
    ("axis_speed", "bcModAxisSpeed", false, "Added to the move speed of the Germans."),
    ("allies_detect", "bcModAlliesDetect", false, "Percent more sight range for the Allies."),
    ("axis_detect", "bcModAxisDetect", false, "Percent more sight range for the Germans."),
    ("allies_jam", "bcModAlliesJam", false, "Percent more chance an Allied weapon jams."),
    ("axis_jam", "bcModAxisJam", false, "Percent more chance a German weapon jams."),
    ("allies_burst_length", "bcModAlliesBurstLength", false, "Percent more rounds in an Allied burst, for a soldier with a burst bonus from a buff."),
    ("axis_burst_length", "bcModAxisBurstLength", false, "Percent more rounds in a German burst, for a soldier with a burst bonus from a buff."),
    ("allies_surprised", "bcModAlliesSurprised", false, "Percent slower Allied reactions."),
    ("axis_surprised", "bcModAxisSurprised", false, "Percent slower German reactions."),
    ("allies_morale_regen", "bcModAlliesMoraleRegen", false, "Added to the 24% chance an Allied soldier under 50 morale gets a point back at each check."),
    ("allies_morale_buff", "bcModAlliesMoraleBuff", false, "Added to the squad's morale as the battle starts."),
    ("allies_max_health", "bcModAlliesMaxHealth", false, "Added to the most health of the player's soldiers as the battle starts, and their health is refilled to it."),
    ("axis_max_health", "bcModAxisMaxHealth", false, "Added to the most health of the Germans there as the battle starts, and their health is refilled to it."),
    ("allies_hp_bonus", "bcModAlliesHpBonus", false, "Added to the squad's health as the battle starts."),
    ("axis_skill", "bcModAxisSkill", false, "Added to the skill of the Germans there as the battle starts."),
    ("axis_troop_bonus", "bcModAxisTroopBonus", false, "Added to how many Germans the battle starts with (30, or 45 in a full assault)."),
    ("allies_no_air", "bcModAlliesNoAir", false, "Percent chance an Allied air call is cancelled; 100 is always. The strafing runs of a German counter-attack go by it too."),
    ("axis_no_air", "bcModAxisNoAir", false, "Percent chance a German air attack is cancelled; 100 is always."),
    ("axis_air_repeat", "bcModAxisAirRepeat", false, "Percent chance a German strafing run, Stuka or leaflet drop comes again; above 0, a Luftwaffe squad joins too."),
    ("axis_no_gear", "bcModAxisNoGear", false, "Percent chance a new German soldier comes without special gear."),
    ("allies_traverse", "bcModAlliesTraverse", false, "Each second, a chance of 3 times this, less 1, in 1000 that an Allied vehicle crosses the field."),
    ("axis_traverse", "bcModAxisTraverse", false, "Each second, a chance of 3 times this, less 1, in 1000 that a German vehicle crosses the field."),
    ("arty", "bcModArty", false, "Each second, this in 240 chance of a German barrage somewhere on the field."),
    ("spawn_fj", "bcModSpawnFJ", false, "Percent chance a German death brings a paratrooper drop at the Allied front. Above 0, a drop zone may also be placed on the map."),
    ("spawn_jagers", "bcModSpawnJagers", false, "Percent chance a German death brings 4 to 8 Jager behind the Allied front. In the Campaign, no more come than are left from earlier battles."),
    ("spawn_haltrack_on_death", "bcModSpawnHaltrackOnDeath", false, "Percent chance a German death brings a German halftrack."),
    ("gravy", "bcModGravy", false, "Percent chance a German death brings an Allied Weasel."),
    ("partisan", "bcModPartisan", false, "Percent chance partisans join when an Allied soldier spots an enemy."),
    ("replacement", "bcModReplacement", false, "This many dead squad members are each replaced by a recruit at the start line."),
    ("field_increase", "bcModfieldIncrease", false, "Percent longer map."),
    ("team_cap", "bcModTeamCap", false, "Win with at least this many in the squad for double experience; with fewer it stays as it is. Above 0, a squad member's death costs those near him at least twice the morale."),
    ("time_cap", "bcModTimeCap", false, "Win within this many seconds for double experience, else none."),
    ("xp_gift", "bcModXpGift", false, "Experience given to the commander as the battle starts."),
    ("extra_item", "bcModExtraItem", false, "More items in supply crates, and one free supply drop within 12 minutes."),
    ("voluntold", "bcModVoluntold", false, "This many of the first soldiers start with 5 less morale and a little experience."),
    ("master_sniper", "bcModMasterSniper", false, "This many Germans there at the start become elite snipers."),
    ("spear_tip", "bcModSpearTip", false, "This many more Germans in one group."),
    ("rear_gear", "bcModRearGear", false, "This many fewer Germans at the start."),
    ("pak88", "bcMod88", false, "This many 88 guns on the map."),
    ("pak40", "bcModPak40", false, "This many Pak 38 guns on the map (the game's text calls them Pak 38/40)."),
    ("pak36", "bcModPak36", false, "This many Pak 36 guns on the map."),
    ("jeep", "bcModJeep", false, "This many Allied jeeps."),
    ("stuart", "bcModStuart", false, "This many Allied Stuarts."),
    ("mine", "bcModMine", false, "This many minefields."),
    ("uxo", "bcModUXO", false, "This many unexploded shells and their craters."),
    ("fort", "bcModFort", false, "Above 0: this many sandbag walls added. Below 0, whatever the number: most of the map's sandbags and trenches removed."),
    ("flag_all_enemies", "bcModFlagAllEnemies", false, "The German vehicles are marked for 30 seconds per point, and spotter planes fly."),
    ("night", "bcModNight", true, "Night: dark, half sight range (not with the IR StG 44), short muzzle-flash marking, no German counter-attacks."),
    ("rain", "bcModRain", true, "Rain: its particles and sound; small fires may go out."),
    ("dark_clouds", "bcModDarkClouds", true, "Clouds over the field; thunder with rain."),
    ("blind", "bcModBlind", true, "The briefing hides the battle conditions. Set here it usually comes too late: use like = \"no_brief\"."),
    ("assault", "bcModAssault", true, "A full assault: 45 Germans near the end line, and Allied paratroopers alongside the squad."),
    ("last_stand", "bcModLastStand", true, "The Germans hold near the end line."),
    ("brandies", "bcModBrandies", true, "Six Brandenburg soldiers in place of the battle's other Germans."),
    ("escort", "bcModEscort", true, "A new lieutenant to keep alive for double experience, else none."),
    ("link", "bcModLink", true, "Reach the middle of the map within 5 minutes for double experience, else none."),
    ("supply", "bcModSupply", true, "Carry the supply crate for double experience, else none."),
    ("titan", "bcModTitan", true, "A howitzer duel: two on each side."),
    ("tiger_fight", "bcModTigerFight", true, "A Tiger, then a Sherman platoon."),
    ("tank_hunter", "bcModTankHunter", true, "Each time an Allied vehicle fires, a 2% chance of a German tank-hunter crew."),
    ("maverick", "bcModMaverick", true, "Three free Allied planes."),
    ("standard", "bcModStandard", true, "Allied soldiers with captured German weapons or training Springfields get the M1 (gunners the BAR)."),
    ("start_boys", "bcModStartBoys", true, "A Boys anti-tank rifle at the start."),
    ("start_gun_crate", "bcModStartGunCrate", true, "A gun crate at the start."),
    ("wire_cutter", "bcModWireCutter", true, "The player's soldiers carry wire cutters."),
];

/// The game's numbers a condition cannot set, and why: `(name, field, why)`.
pub const BC_MODS_UNUSED: &[(&str, &str, &str)] = &[
    (
        "allies_air_repeat",
        "bcModAlliesAirRepeat",
        "the game never reads it",
    ),
    (
        "axis_grouping",
        "bcModAxisGrouping",
        "the game never reads it",
    ),
    (
        "allies_grouping",
        "bcModAlliesGrouping",
        "the game never reads it",
    ),
    (
        "axis_hp_bonus",
        "bcModAxisHpBonus",
        "the game never reads it",
    ),
    (
        "axis_morale_regen",
        "bcModAxisMoraleRegen",
        "the game never reads it",
    ),
    ("trust", "bcModtrust", "the game never reads it"),
    (
        "ace_sniper",
        "bcModAceSniper",
        "the game reads it but does nothing with it",
    ),
    (
        "axis_morale_buff",
        "bcModAxisMoraleBuff",
        "the game adds allies_morale_buff to the Germans in its place",
    ),
    (
        "linked",
        "bcModLinked",
        "it is the game's link-up result, not a condition's number",
    ),
];

/// Call-ins a condition's `blocks` refuses.
pub const CALL_IN_KINDS: &[&str] = &["artillery", "airstrike", "spotter", "supply", "armour"];

/// The feature name a mod lists for a condition's `bc_mods`, `darkness` and `blocks`.
pub const CONDITION_KEYS_FEATURE: &str = "condition_keys";

/// The feature name for an ability's `reveal`, `heal`, `reinforce` and `uses`.
pub const ABILITY_KINDS_FEATURE: &str = "ability_kinds";

/// The feature name for unit variants and class looks: a soldier drawn with his own look.
pub const UNIT_ART_FEATURE: &str = "unit_art";

/// The feature name for launchers drawn over the soldier: `[launchers]` and hold points.
pub const HELD_LAUNCHERS_FEATURE: &str = "held_launchers";

/// The game's launchers a `[launchers.<id>]` entry can name, besides a launcher round's id.
pub const GAME_LAUNCHERS: &[&str] = &[
    "faust",
    "improved_faust",
    "fliegerfaust",
    "shrek",
    "bazooka",
];

/// The frames a soldier holds a launcher in: they take hold points and `<frame>_over` frames
/// (as do a launcher round's pose frames).
pub const HOLD_FRAMES: &[&str] = &[
    "bazooka",
    "bazooka1",
    "bazooka2",
    "bazookaFired",
    "faustFired",
];

pub const CONDITION_PLACES: &[&str] = &[
    "start", "front", "middle", "enemy", "anywhere", "squad", "line",
];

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
    ("k98", 18),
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
    ("scopedG43", 2),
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
    ("mg42", 1),
    ("mg15", 1),
    ("mg34", 1),
    ("tommy", 0),
    ("stenMKVI", 1),
    ("sten", 0),
    ("bar", 0),
    ("johnson", 0),
    ("m3", 0),
    ("m38", 0),
    ("mp40", 1),
    ("mp41", 0),
    ("ppsh41", 0),
    ("stg44", 0),
    ("irstg44", 7),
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

/// QuarterMaster's own buff numbers, beside the game's: (name, lowest, highest, whole number).
/// `plates`: hits stopped before damage, filled when the buff starts, at a battle's start and
/// from a supply crate. `morale_resist` and `bleed_resist`: the share of morale lost and of the
/// chance to bleed taken away. `wall_pass_bonus`: added to the chance in 100 that the holder's
/// grenades go through a building's wall. `block_front`: the share of bullets from in front of
/// him stopped. `morale_damage`: the morale his shots take, more (or less) by this share.
/// `ammo_bonus`: added to his penetration against cover on the ground, as the game's special
/// ammo adds 10. `max_ammo_bonus`: his magazine, larger (or smaller) by this share.
/// `morale_per_second`: morale given each second up to his most, or taken.
pub const QM_BUFF_STATS: &[(&str, f64, f64, bool)] = &[
    ("plates", 0.0, 20.0, true),
    ("morale_resist", 0.0, 1.0, false),
    ("bleed_resist", 0.0, 1.0, false),
    ("wall_pass_bonus", -100.0, 100.0, false),
    ("block_front", 0.0, 1.0, false),
    ("morale_damage", -1.0, 2.0, false),
    ("ammo_bonus", -100.0, 100.0, false),
    ("max_ammo_bonus", -1.0, 3.0, false),
    ("morale_per_second", -100.0, 100.0, false),
];

/// Numbers a buff gives the objects that hold it or that its aura reaches, and damage over
/// time: (name, lowest, highest, whole number). `cover`: added to the object's cover. `sight`:
/// the object blocks sight within this radius. `blast_resist`: the chance in 100 that a blast
/// leaves it standing. `burns`: fire catches it. `damage_per_second`: health taken each second
/// from whoever has the buff.
pub const OBJECT_BUFF_STATS: &[(&str, f64, f64, bool)] = &[
    ("cover", -100.0, 100.0, false),
    ("sight", 0.0, 1000.0, false),
    ("blast_resist", 0.0, 100.0, false),
    ("burns", 0.0, 100.0, false),
    ("damage_per_second", 0.0, 1000.0, false),
];

/// The feature name a mod lists for buffs held by objects (`held_by` objects, trees, groups),
/// an aura's `scale`, `max` and `targets = "objects"`, and `OBJECT_BUFF_STATS`.
pub const OBJECT_BUFFS_FEATURE: &str = "object_buffs";

/// The feature name a mod lists for `[map_types.<id>.groups]`.
pub const MAP_GROUPS_FEATURE: &str = "map_groups";

/// The feature name a mod lists for `QM.Obstacles` and a mark's `obstacle`: the game's
/// steering hooks come only for a mod that lists it.
pub const OBSTACLES_FEATURE: &str = "obstacles";

/// The feature name a mod lists for `QM.Particles` and `QM.Draw`'s particle layers: the hooks
/// round the game's two particle loops come only for a mod that lists it.
pub const PARTICLES_FEATURE: &str = "particles";

/// The feature name a mod lists for `QM.Decals` and `QM.Draw`'s decal layer: the hook round the
/// game's decal loop comes only for a mod that lists it.
pub const DECALS_FEATURE: &str = "decals";

/// The feature name a mod lists for `QM.Zones` and a map type's `zone`: the hook that draws
/// zones comes only for a mod that lists it.
pub const ZONES_FEATURE: &str = "zones";

/// The feature name a mod lists for `[[spawn_zones]]`, `QM.Spawns` and a map type's `spawns`.
pub const SPAWN_ZONES_FEATURE: &str = "spawn_zones";

/// The feature name a mod lists for `QM.AI.plan`, `patrol` and `follow`, a zone's `retake`, and
/// `side` and a patrol in `orders` on spawn zones and garrisons (3.1.0).
pub const AI_ORDERS_FEATURE: &str = "ai_orders";

/// The feature name a mod lists for `QM.Damage`: the hooks where the game wounds a soldier come
/// only for a mod that lists it (3.1.0).
pub const DAMAGE_HOOK_FEATURE: &str = "damage_hook";

/// The feature name a mod lists for `QM.Damage.on_vehicle` and a vehicle's `damage_from`: the
/// hooks where the game damages a vehicle come only for a mod that lists it (4.0.0).
pub const VEHICLE_HITS_FEATURE: &str = "vehicle_hits";

/// The feature name a mod lists for a map type's `height` to be ground to fight on: the hooks in
/// the game's limits come only for a mod that lists it (3.1.0).
pub const TALL_MAPS_FEATURE: &str = "tall_maps";

/// The feature name a mod lists for `QM.Camera`: zoom, and an interface that keeps its place
/// whatever the camera does (3.1.0).
pub const CAMERA_FEATURE: &str = "camera";

/// The feature name a mod lists for `QM.Fire` and the map object `fire` (3.1.0).
pub const FIRE_FEATURE: &str = "fire";

/// The feature name a mod lists for a vehicle's `fixed_gun`, a turret gun's `flame` and `crew`,
/// and `gibs` on `dismounts` (3.1.0).
pub const VEHICLE_GUNS_FEATURE: &str = "vehicle_guns";

/// The feature name a mod lists for a weapon's `pose` (3.1.0).
pub const WEAPON_POSES_FEATURE: &str = "weapon_poses";

/// The feature name a mod lists for a faction's `[standard_issue]` (3.1.0).
pub const STANDARD_ISSUE_FEATURE: &str = "standard_issue";

/// The feature name a mod lists for a buff's `morale_per_second` (3.1.0).
pub const STEADY_MORALE_FEATURE: &str = "steady_morale";

/// The feature name a mod lists for the menus mods share, `QM.UI` (3.2.0).
pub const UI_FEATURE: &str = "ui";

/// The feature name a mod lists for `QM.Draw`'s soldiers, animals, vehicles and planes, and for
/// `QM.Draw.at`: the hooks come only for a mod that lists it (4.0.0).
pub const DRAW_LAYERS_FEATURE: &str = "draw_layers";

/// The feature name a mod lists for `QM.Files`: the mods in the game and their files (4.0.0).
pub const MOD_FILES_FEATURE: &str = "mod_files";

/// The feature name a mod lists for `[bodies]` and `QM.Bodies`: a soldier's size in play (4.0.0).
pub const BODIES_FEATURE: &str = "bodies";

/// The feature name a mod lists for `[soldiers]` and `QM.Soldiers`: what a unit's soldiers are
/// made with (4.0.0).
pub const SOLDIERS_FEATURE: &str = "soldiers";

/// The feature name a mod lists for `replaces` on an `[[explosions]]` entry, and for naming one of
/// `OTHER_EXPLOSIONS` anywhere (4.0.0).
pub const GAME_EXPLOSIONS_FEATURE: &str = "game_explosions";

/// The feature name a mod lists for `[[vehicle_variants]]` and a vehicle's `weight` in `qm.toml`
/// (4.0.0).
pub const VARIANT_TABLES_FEATURE: &str = "variant_tables";

/// The feature name a mod lists for `[[game_modes]]` and `QM.Mode`'s modes of a mod's own: their
/// saves, battles, ends and cards (4.0.0).
pub const GAME_MODES_FEATURE: &str = "game_modes";

/// The feature name a mod lists for `[hud]` and `QM.Hud`: the battle's screen. It brings the
/// camera's hooks too, which place what is drawn there (4.0.0).
pub const HUD_FEATURE: &str = "hud";

/// The feature name a mod lists for `[scenes]` and `QM.Scenes` (4.0.0).
pub const SCENES_FEATURE: &str = "scenes";

/// The feature name a mod lists for `beam`, and a tracer or casing of its own, on weapons and
/// vehicles' guns: their hooks come only for a mod that lists it (4.0.0).
pub const WEAPON_LOOKS_FEATURE: &str = "weapon_looks";

/// The feature name a mod lists for `[[weapons]]` and `[weapon_kinds]` in `qm.toml` and
/// `QM.Weapons.define` (4.0.0).
pub const WEAPON_TABLES_FEATURE: &str = "weapon_tables";

/// The feature name a mod lists for `[formations]` and `QM.Formations` (4.0.0).
pub const FORMATIONS_FEATURE: &str = "formations";

/// The feature name a mod lists for `QM.AI.fire`, `QM.AI.shoot` and a plan's `fire` (4.0.0).
pub const HOLD_FIRE_FEATURE: &str = "hold_fire";

/// The feature name a mod lists for `QM.Save.shared` (4.0.0).
pub const SHARED_SAVE_FEATURE: &str = "shared_save";

/// The feature name a mod lists for `most` on a sound line and `sound_most` on a weapon (4.0.0).
pub const SOUND_LIMITS_FEATURE: &str = "sound_limits";

/// The feature name a mod lists for `QM.Conditions.set` and the event `condition_end` (4.0.0).
pub const CHANGE_CONDITIONS_FEATURE: &str = "change_conditions";

/// The feature name a mod lists for `QM.AI.on_sight` (4.0.0).
pub const ON_SIGHT_FEATURE: &str = "on_sight";

/// The feature name a mod lists for `obstruction` on a weapon (4.0.0).
pub const OBSTRUCTION_FEATURE: &str = "obstruction";

/// The vehicles with a main gun in a turret, which `fixed_gun` can fix in the hull.
pub const TURRET_GUN_VEHICLES: &[&str] = &[
    "sherman",
    "stuart",
    "churchill",
    "m10",
    "greyHound",
    "panzer4",
    "panther",
    "tiger",
    "puma",
];

/// The soldier's states a weapon's `pose` can change: the ones the game draws his weapon in.
pub const POSE_STATES: &[&str] = &[
    "idle",
    "aim",
    "fire",
    "proneAim",
    "proneFire",
    "pinned",
    "pinCover",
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
    "unjam1",
    "unjam2",
    "attack1",
    "attack2",
    "attack3",
    "attack4",
    "parry",
    "fragThrow1",
    "fragThrow2",
    "fragThrow3",
    "flare1",
    "flare2",
    "flare3",
    "call",
    "observe",
    "smoking",
    "analyze",
    "brief",
    "jagerMove",
];

/// The feature name a mod lists to use `QM_BUFF_STATS`.
pub const BUFF_NUMBERS_FEATURE: &str = "buff_numbers";

/// The feature name a mod lists to give a buff `aura` or `held_by`.
pub const BUFF_AURAS_FEATURE: &str = "buff_auras";

/// The game's item lists a `[pools]` entry can change: the pool's name and what it is.
pub const ITEM_POOLS: &[(&str, &str)] = &[
    ("loot", "the random loot of supply depots, wrecked supply vehicles and the loot ribbons (lootTable in main.lua)"),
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
            "priest",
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
    ("armor", "armor", "1: soft-skinned (rifle fire can kill the crew); 2: armoured (rifle fire does nothing; explosions and anti-tank weapons hurt it)."),
    ("speed", "speed", "Top speed in pixels a second."),
    ("pivot_speed", "pivotSpeed", "How fast the hull turns, in radians a second."),
    ("turret_speed", "turretSpeed", "How fast the turret turns, in radians a second."),
    ("turret_fov", "turretFOV", "How far to either side of straight ahead the turret looks for soldiers, in degrees (360: all round)."),
    ("vehicle_fov", "vehicleFOV", "How far to either side of straight ahead the hull looks for soldiers, in degrees (360: all round)."),
    ("detect_range", "detectRange", "How far it sees, in pixels."),
    ("skill", "skill", "The crew's aim: about the chance in 100 that a main gun shot hits, before bonuses."),
    ("morale", "morale", "No effect on a crew."),
    ("max_morale", "maxMorale", "No effect on a crew."),
    ("reload_time", "reloadTime", "Least seconds between main gun shots; the game adds up to as much again at random."),
    ("at_dam", "atDam", "The most a direct hit by the main gun takes off a vehicle, rolled from 1 (game: 75; 125 Sherman and Churchill; 150 Tiger and Panther; 175 M10, M5 and Pak 88)."),
    ("cannon_ammo", "cannonAmmo", "Main gun rounds. Classic and Trench mode use none up."),
    ("coax_damage", "coaxDamage", "No effect: the game rolls the same damage whatever it is."),
    ("coax_max_burst", "coaxMaxBurst", "A machine-gun burst is 3 rounds to this plus 2."),
    ("coax_max_burst_timer", "coaxMaxBurstTimer", "Seconds between machine-gun rounds."),
    ("coax_current_ammo", "coaxCurrentAmmo", "Machine-gun rounds loaded as it arrives. Every reload loads 250."),
    ("coax_max_ammo", "coaxMaxAmmo", "No effect: the machine gun never runs out for good."),
    ("second_turret_damage", "secondTurretDamage", "No effect: the half-track's second gun sets its own when it is fitted."),
    ("second_turret_max_burst", "secondTurretMaxBurst", "No effect: the half-track's second gun sets its own when it is fitted."),
    ("rockets", "rockets", "Rockets loaded, for nebel and landMattress only. A salvo starts only with a full load, so set 0 or max_rockets."),
    ("max_rockets", "maxRockets", "Rockets in a full load, for nebel and landMattress only."),
    ("rockets_rof", "rocketsROF", "Seconds between rockets, for nebel and landMattress only."),
    ("operational_timer", "operationalTimer", "Seconds it stays before it leaves (999: it stays). Classic and Trench mode send none away for it."),
    ("no_fire_timer", "noFireTimer", "How many of its decisions pass after it arrives before it may fire. It decides every one to two seconds."),
    ("max_passengers", "maxPassengers", "No effect: the game never checks it. dismounts sets the riders."),
    ("smoke", "smoke", "Smoke grenades it can pop."),
    ("extinguisher", "extinguisher", "No effect: no vehicle uses one."),
    ("small_arms_kill", "qmSmallArmsKill", "Chance in 100 that a rifle or machine-gun hit destroys it outright (game: 25 for the Goliath, 0 for the rest; 100: every hit)."),
    ("crew_hit", "qmCrewHit", "Chance in 100 that a rifle or machine-gun hit on a soft-skinned vehicle (armor 1) hits a crewman or rider (game: 25; 100: every hit). A tenth of the shooter's soft-skin bonus is added. The horse cart never rolls it."),
];

/// The vehicle numbers the game keeps and never goes by.
pub const VEHICLE_STATS_WITHOUT_EFFECT: &[&str] = &[
    "morale",
    "max_morale",
    "coax_damage",
    "coax_max_ammo",
    "second_turret_damage",
    "second_turret_max_burst",
    "max_passengers",
    "extinguisher",
];

/// The vehicle numbers that are chances in 100.
pub const VEHICLE_CHANCES: &[&str] = &["small_arms_kill", "crew_hit"];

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
    ("priest", "spawnPriest", false),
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

/// Vehicles whose wreck in the game is another vehicle's image, as `(tag, the global it
/// leaves)`: every other vehicle leaves `<tag>_husk`. QuarterMaster's own wreck for one of
/// these (a faction's `husk`, qm.toml's `wreck`) is put in place of the shared one.
pub const SHARED_WRECKS: &[(&str, &str)] = &[
    ("m20", "greyHound_husk"),
    ("churchill", "sherman_husk"),
    ("howitzer", "m5_husk"),
    ("germHowitzer", "m5_husk"),
    ("landMattress", "m5_husk"),
];

/// Vehicles that leave no wreck in the game, only debris.
pub const NO_WRECK: &[&str] = &["goliath"];

/// The image global the game leaves as a vehicle's wreck; None when it leaves none.
pub fn wreck_left(tag: &str) -> Option<String> {
    if NO_WRECK.contains(&tag) {
        return None;
    }
    Some(
        SHARED_WRECKS
            .iter()
            .find(|(t, _)| *t == tag)
            .map_or_else(|| format!("{tag}_husk"), |(_, g)| g.to_string()),
    )
}

/// The mod.json feature for placed objects (`place` on conditions and abilities, `qm.toml`'s
/// `[map]`, `QM.Map`).
pub const PLACED_OBJECTS_FEATURE: &str = "placed_objects";

/// The mod.json feature for map object variants (`[sprites] <image> = { variants }`).
pub const MAP_VARIANTS_FEATURE: &str = "map_variants";

/// The mod.json feature for a condition's `objective`.
pub const OBJECTIVES_FEATURE: &str = "objectives";

/// The mod.json feature for `QM.Debrief`: a mod's lines on the screens after a battle.
pub const DEBRIEF_FEATURE: &str = "debrief_lines";

/// The mod.json feature for `QM.TP.cap`: the hook in the game's `giveTp` that reads the cap.
pub const TP_CAP_FEATURE: &str = "tp_cap";

/// The mod.json feature for `[[waves]]`, the enemy's soldiers and vehicles by wave and battle.
pub const WAVES_FEATURE: &str = "wave_tables";

/// The feature a mod lists for guided ordnance: the hook that steers a guided round in flight.
pub const GUIDED_FEATURE: &str = "guided_ordnance";

/// The feature a mod lists for drones (`kind = "loiter"`): the hook that flies them.
pub const LOITER_FEATURE: &str = "loiter_ordnance";
/// The feature a mod lists for aircraft that land (`kind = "lands"`): the hook that draws them.
pub const AIRCRAFT_FEATURE: &str = "aircraft_ordnance";

/// The feature a mod lists for `[[civilians]]` and `QM.Civilians` (2.4.0).
pub const CIVILIANS_FEATURE: &str = "civilians";

/// The feature a mod lists for `[map_types]`, `[map] types` and `QM.Maps` (2.4.0).
pub const MAP_TYPES_FEATURE: &str = "map_types";

/// The feature a mod lists for `QM.AI`, the AI hook (2.4.0).
pub const AI_HOOK_FEATURE: &str = "ai_hook";

/// The feature a mod lists for `[resources]`, costs, drains and `QM.Resources` (2.4.0).
pub const RESOURCES_FEATURE: &str = "resources";

/// What an objective asks of the squad (`objectives_runtime.lua`'s `QM.Objectives.KINDS`).
pub const OBJECTIVE_KINDS: &[&str] = &[
    "reach", "hold", "destroy", "timer", "carry", "escort", "clear",
];

/// Where an objective's target, crate or escort can be: `PLACE_AT` without `click` (no one
/// clicks for a condition) and `squad` (near an enemy soldier, for call-ins).
pub const OBJECTIVE_AT: &[&str] = &["start", "front", "enemy", "anywhere", "line"];

/// One of the game's map objects `QM.Map` can put down (`map_runtime.lua`'s `QM.Map.OBJECTS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameObject {
    /// Its name in `place` (`object = "car"`).
    pub name: &'static str,
    /// The list the game keeps it in: `placeables`, `deco`, `buildings` or `rocks`.
    pub list: &'static str,
    /// Its images (one picked at random where there are several).
    pub images: &'static [&'static str],
    /// The game's builder that puts one at a spot, where QuarterMaster uses it.
    pub build: Option<&'static str>,
    /// Whether it gives cover.
    pub cover: bool,
    /// The image the game leaves when it destroys one (the game destroys every standing object
    /// in a blast; some leave nothing but debris that flies off).
    pub destroyed: Option<&'static str>,
}

const fn obj(
    name: &'static str,
    list: &'static str,
    images: &'static [&'static str],
    build: Option<&'static str>,
    cover: bool,
    destroyed: Option<&'static str>,
) -> GameObject {
    GameObject {
        name,
        list,
        images,
        build,
        cover,
        destroyed,
    }
}

/// The objects that keep their builder's cover whatever `cover` says: QM.Map builds them aside
/// and moves them.
pub const OWN_COVER: &[&str] = &[
    "church",
    "bigHouse",
    "barn",
    "farmHouse",
    "smallHouse",
    "tinyHouse",
    "manor",
    "workshop",
    "tent",
    "woodBunker",
    "concreteBunker",
    "ruins",
    "ruinedTower",
];

/// The game's map objects `place` and `QM.Map.place` put down, read from the game's builders
/// (`mapBuild.lua`, `createSandBagWall2`) and its `destruction`.
pub const GAME_OBJECTS: &[GameObject] = &[
    obj(
        "river",
        "deco",
        &["river"],
        Some("createRiver"),
        false,
        None,
    ),
    obj(
        "bridge",
        "deco",
        &["bridge"],
        Some("createBridge"),
        false,
        None,
    ),
    obj(
        "crater",
        "deco",
        &["crater"],
        Some("createCraters"),
        false,
        None,
    ),
    obj(
        "bigWater",
        "deco",
        &["bigWater"],
        Some("createBigWater"),
        false,
        None,
    ),
    // QuarterMaster's own builders (QM.Map.MAKERS), as the game's make them at a spot.
    obj(
        "tomb",
        "placeables",
        &["tomb1", "tomb2", "tomb3"],
        None,
        true,
        Some("tombDestroyed"),
    ),
    obj("minefield", "mineField", &[], None, false, None),
    obj("fire", "fire", &[], None, false, None),
    obj(
        "magdeburgHouse",
        "buildings",
        &["magdeburgHouse"],
        None,
        true,
        None,
    ),
    obj(
        "sandBags",
        "placeables",
        &["sandBags"],
        Some("createSandBagWall2"),
        true,
        None,
    ),
    obj(
        "barrelWall",
        "placeables",
        &["barrelWall1", "barrelWall2"],
        Some("placeBarrelWall"),
        true,
        None,
    ),
    obj(
        "barricade",
        "placeables",
        &["barricade"],
        Some("createBarricade"),
        true,
        Some("barricade_destroyed"),
    ),
    obj(
        "civilianTruck",
        "placeables",
        &["civilianTruck1"],
        Some("placeCivilianTruck"),
        true,
        Some("civilianTruckDestroyed"),
    ),
    obj(
        "tanker",
        "placeables",
        &["tanker"],
        Some("placeTanker"),
        false,
        Some("tankerDestroyed"),
    ),
    obj(
        "entanglement",
        "placeables",
        &["entanglement"],
        Some("createEntanglement"),
        false,
        Some("entanglementDestroyed"),
    ),
    obj(
        "cisternWagon",
        "placeables",
        &["cisternWagon"],
        Some("createCisternWagon"),
        false,
        Some("boxCar_destroyed"),
    ),
    obj(
        "radar",
        "placeables",
        &["radarBase2"],
        Some("createGermanEW"),
        false,
        None,
    ),
    obj(
        "defensivePosition",
        "deco",
        &["defensivePosition"],
        Some("createDefensivePosition"),
        true,
        None,
    ),
    obj(
        "mortarPit",
        "deco",
        &["mortarPit"],
        Some("createAchMortarPit"),
        true,
        None,
    ),
    obj(
        "shellScrape",
        "deco",
        &["shellScrape"],
        Some("createShellScrape"),
        true,
        None,
    ),
    obj(
        "improvisedTrench",
        "deco",
        &["improvisedTrench"],
        Some("createImprovisedTrench"),
        true,
        None,
    ),
    obj(
        "rubble",
        "deco",
        &["achRubbles"],
        Some("createAchRubble"),
        true,
        None,
    ),
    obj(
        "reinforcedWagon",
        "deco",
        &["trainReinforcedWagon"],
        Some("createReinforcedWagon"),
        true,
        None,
    ),
    obj(
        "flatBed",
        "deco",
        &["flatBed"],
        Some("createFlatBed"),
        false,
        None,
    ),
    obj(
        "germanBuilding",
        "buildings",
        &["germanBuilding"],
        Some("createGermanBuilding"),
        true,
        None,
    ),
    obj(
        "mediumGermanBuilding",
        "buildings",
        &["mediumGermanBuilding"],
        Some("createMediumGermanBuilding"),
        true,
        None,
    ),
    obj(
        "cityBlock",
        "buildings",
        &["cityBlock"],
        Some("createCityBlock"),
        true,
        None,
    ),
    obj(
        "boxCar",
        "buildings",
        &["boxCar"],
        Some("createBoxCar"),
        true,
        None,
    ),
    obj(
        "bunker",
        "buildings",
        &["bunker2b"],
        Some("createNewBunker2"),
        true,
        None,
    ),
    // Buildings whose builders choose their own spot: QM.Map builds them aside and moves them,
    // floors and all, to the spot (2.4.0).
    obj(
        "church",
        "buildings",
        &["church"],
        Some("createChurch"),
        true,
        None,
    ),
    obj(
        "bigHouse",
        "buildings",
        &["bigHouse"],
        Some("createBigHouse"),
        true,
        None,
    ),
    obj(
        "barn",
        "buildings",
        &["barn"],
        Some("createBarn"),
        true,
        None,
    ),
    obj(
        "farmHouse",
        "buildings",
        &["farmHouse"],
        Some("createFarmHouse"),
        true,
        None,
    ),
    obj(
        "smallHouse",
        "buildings",
        &["smallHouse"],
        Some("createSmallHouse"),
        true,
        None,
    ),
    obj(
        "tinyHouse",
        "buildings",
        &["tinyHouse"],
        Some("createTinyHouse"),
        true,
        None,
    ),
    obj(
        "manor",
        "buildings",
        &["manor"],
        Some("createManor"),
        true,
        None,
    ),
    obj(
        "workshop",
        "buildings",
        &["workshop"],
        Some("createWorkshop"),
        true,
        None,
    ),
    obj(
        "tent",
        "buildings",
        &["tent"],
        Some("createTent"),
        true,
        None,
    ),
    obj(
        "woodBunker",
        "buildings",
        &["bunker1"],
        Some("createBunker"),
        true,
        None,
    ),
    obj(
        "concreteBunker",
        "buildings",
        &["bunker2a"],
        Some("createConcreteBunker"),
        true,
        None,
    ),
    obj(
        "ruins",
        "deco",
        &["ruins1", "ruins2"],
        Some("createRuins1"),
        true,
        None,
    ),
    obj(
        "ruinedTower",
        "deco",
        &["fortRuined"],
        Some("createRuinedTower"),
        true,
        None,
    ),
    obj(
        "rock",
        "rocks",
        &["rock1", "rock2", "rock3", "rock4", "rock5"],
        Some("createRock2"),
        false,
        None,
    ),
    obj(
        "car",
        "placeables",
        &["car"],
        None,
        true,
        Some("car_destroyed"),
    ),
    obj(
        "cart",
        "placeables",
        &["cart"],
        None,
        true,
        Some("crate2_destroyed"),
    ),
    obj(
        "bigCart",
        "placeables",
        &["bigCart"],
        None,
        true,
        Some("crate2_destroyed"),
    ),
    obj(
        "hayStack",
        "placeables",
        &["hayStack"],
        None,
        true,
        Some("hayStack_destroyed"),
    ),
    obj(
        "hayBale",
        "placeables",
        &["hayBale"],
        None,
        false,
        Some("hayBale_destroyed"),
    ),
    obj(
        "brickStack",
        "placeables",
        &["brickStack"],
        None,
        true,
        Some("crate2_destroyed"),
    ),
    obj("woodPile", "placeables", &["woodPile1"], None, true, None),
    obj("plankPile", "placeables", &["plankPile"], None, true, None),
    obj("obstacle", "placeables", &["obstacle"], None, true, None),
    obj(
        "fence1",
        "placeables",
        &["fence1"],
        None,
        true,
        Some("fence1_destroyed"),
    ),
    obj(
        "fence2",
        "placeables",
        &["fence2"],
        None,
        true,
        Some("fence2_destroyed"),
    ),
    obj(
        "fence3",
        "placeables",
        &["fence3"],
        None,
        true,
        Some("fence3_destroyed"),
    ),
    obj(
        "achWall",
        "placeables",
        &["achWall"],
        None,
        true,
        Some("achWallDestroyed"),
    ),
    obj(
        "barbWire",
        "placeables",
        &["barbWire"],
        None,
        false,
        Some("barbWireDestroyed"),
    ),
    obj(
        "dragonTooth",
        "placeables",
        &["dragonTooth"],
        None,
        true,
        Some("dragonTooth_destroyed"),
    ),
    obj(
        "crate",
        "placeables",
        &["crate1", "crate2", "crate3", "crate4", "crate5", "crate6"],
        None,
        false,
        Some("crate1_destroyed"),
    ),
    obj(
        "barrel",
        "placeables",
        &["barrel1", "barrel2"],
        None,
        false,
        Some("crate2_destroyed"),
    ),
    obj(
        "wheelBarrow",
        "placeables",
        &["wheelBarrow"],
        None,
        false,
        Some("crate2_destroyed"),
    ),
    obj(
        "ammoCrate",
        "placeables",
        &[
            "ammoCrateLargeClosed",
            "ammoCrateMedClosed",
            "ammoCrateSmallClosed",
        ],
        None,
        false,
        Some("crate1_destroyed"),
    ),
    obj(
        "bench",
        "placeables",
        &["bench"],
        None,
        false,
        Some("bench_destroyed"),
    ),
    obj("trench", "deco", &["trench"], None, true, None),
    obj(
        "prop",
        "placeables",
        &["crate1"],
        None,
        false,
        Some("crate1_destroyed"),
    ),
    obj("decal", "deco", &["dirt1"], None, false, None),
];

/// One of the game's map objects by its `place` name.
pub fn game_object(name: &str) -> Option<&'static GameObject> {
    GAME_OBJECTS.iter().find(|o| o.name == name)
}

/// Where a `place` entry's objects go: a condition's places, and `click` (an ability's spot).
pub const PLACE_AT: &[&str] = &[
    "start", "front", "middle", "enemy", "anywhere", "squad", "line", "click",
];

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

/// Vehicles the game spawns with no turret (`turret = 0`), so it never draws their
/// `<tag>Turret` image: their guns are part of the body. `pak36b` is the Pak 36 as it fires.
pub const TURRETLESS_VEHICLES: &[&str] = &[
    "opel",
    "deuce",
    "clownCar",
    "m5",
    "howitzer",
    "germHowitzer",
    "pak36",
    "pak36b",
    "pak38",
    "nebel",
    "landMattress",
    "flak30",
    "goliath",
    "sdkfz2",
    "weasel",
    "bike",
    "horseCart",
    "ambulance",
    "stug",
    "wespe",
    "priest",
];

/// Each game vehicle as its spawn sets it up for drawing: (tag, it has a turret the game turns
/// and draws as `<tag>Turret`, it draws `<tag>Driver` while the driver is in, it draws
/// `<tag>Gunner` while the gunner is in). Read from the `spawn*` functions: the last value a
/// tag's spawns set.
pub const VEHICLE_DRAW: &[(&str, bool, bool, bool)] = &[
    ("ambulance", false, false, false),
    ("armoredCannon", true, false, false),
    ("benz", true, true, true),
    ("bike", false, true, true),
    ("bofor", true, true, true),
    ("brestCannon", true, false, false),
    ("churchill", true, false, false),
    ("clownCar", false, false, false),
    ("deuce", false, false, false),
    ("flak30", false, true, true),
    ("flak38", true, false, true),
    ("flakPanzer", true, false, true),
    ("germHowitzer", false, true, true),
    ("goliath", false, false, false),
    ("greyHound", true, true, true),
    ("halfTrack", true, false, true),
    ("horseCart", false, false, true),
    ("howitzer", false, true, true),
    ("jeep", true, true, true),
    ("kubel", true, true, true),
    ("landMattress", false, true, true),
    ("m10", true, true, true),
    ("m20", true, true, true),
    ("m2hb", true, false, true),
    ("m5", false, true, true),
    ("nebel", false, true, true),
    ("opel", false, false, false),
    ("pak36", false, true, true),
    ("pak38", false, true, true),
    ("pak88", true, true, true),
    ("panther", true, false, false),
    ("panzer4", true, false, false),
    ("puma", true, true, false),
    ("r35", true, false, false),
    ("sdkfz", true, false, true),
    ("sdkfz2", false, true, true),
    ("sdkfz222", true, false, true),
    ("sherman", true, false, false),
    ("stuart", true, false, false),
    ("stug", false, false, false),
    ("tiger", true, false, false),
    ("weasel", false, true, false),
    ("wespe", false, true, true),
    ("priest", false, true, true),
    ("zb60", true, false, true),
];

/// How the game draws a vehicle: (turret, driver image, gunner image); `None` for a tag no
/// spawn sets up.
pub fn vehicle_draw(tag: &str) -> Option<(bool, bool, bool)> {
    VEHICLE_DRAW
        .iter()
        .find(|(t, ..)| *t == tag)
        .map(|(_, turret, driver, gunner)| (*turret, *driver, *gunner))
}

/// Each game vehicle's turret as its spawn sets it: (tag, `turretSpeed` in radians a second,
/// `armor`: 1 soft skin, 2 armoured, which `turretManned` reads). Read from the `spawn*`
/// functions: the last value a tag's spawns set.
pub const VEHICLE_TURRET: &[(&str, f64, u8)] = &[
    ("ambulance", 0.5, 1),
    ("armoredCannon", 0.15, 2),
    ("benz", 0.5, 1),
    ("bike", 0.0, 1),
    ("bofor", 0.75, 1),
    ("brestCannon", 0.15, 2),
    ("churchill", 0.25, 2),
    ("clownCar", 0.5, 1),
    ("deuce", 0.5, 1),
    ("flak30", 0.1, 1),
    ("flak38", 0.4, 1),
    ("flakPanzer", 0.28, 1),
    ("germHowitzer", 0.1, 1),
    ("goliath", 0.0, 2),
    ("greyHound", 0.25, 1),
    ("halfTrack", 0.5, 1),
    ("horseCart", 0.0, 1),
    ("howitzer", 0.1, 1),
    ("jeep", 0.5, 1),
    ("kubel", 0.5, 1),
    ("landMattress", 0.1, 1),
    ("m10", 0.039, 1),
    ("m20", 0.4, 1),
    ("m2hb", 0.75, 1),
    ("m5", 0.1, 1),
    ("nebel", 0.1, 1),
    ("opel", 0.5, 1),
    ("pak36", 0.1, 1),
    ("pak38", 0.1, 1),
    ("pak88", 0.44, 1),
    ("panther", 0.1, 2),
    ("panzer4", 0.24, 2),
    ("puma", 0.2, 2),
    ("r35", 0.15, 2),
    ("sdkfz", 0.5, 1),
    ("sdkfz2", 0.0, 1),
    ("sdkfz222", 0.5, 1),
    ("sherman", 0.418, 2),
    ("stuart", 0.4, 2),
    ("stug", 0.0, 2),
    ("tiger", 0.19, 2),
    ("weasel", 0.0, 1),
    ("wespe", 0.0, 1),
    ("priest", 0.0, 1),
    ("zb60", 0.5, 1),
];

/// A vehicle's turret speed (radians a second) and armour, as its spawn sets them.
pub fn vehicle_turret(tag: &str) -> Option<(f64, u8)> {
    VEHICLE_TURRET
        .iter()
        .find(|(t, ..)| *t == tag)
        .map(|(_, speed, armor)| (*speed, *armor))
}

/// The vehicle a turret image belongs to, when the game never draws that turret.
pub fn undrawn_turret(global: &str) -> Option<&'static str> {
    let tag = global.strip_suffix("Turret")?;
    TURRETLESS_VEHICLES.iter().find(|t| **t == tag).copied()
}

/// Why an image of a turretless vehicle never shows, for a warning after `{at}: `.
pub fn undrawn_turret_note(global: &str) -> Option<String> {
    undrawn_turret(global).map(|tag| {
        format!(
            "{tag} has no turret in the game, so {global} never shows. Draw the gun into the body, or give it as one of the vehicle's turrets."
        )
    })
}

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

/// The game's explosions with a short name, and the tag `createExplosion` knows them by. Their
/// numbers, and those of the others, are in QuarterMaster's grenade runtime.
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

/// The game's other explosions, by the tag alone. Every key that names an explosion takes both
/// lists; one of these needs `GAME_EXPLOSIONS_FEATURE`.
pub const OTHER_EXPLOSIONS: &[&str] = &[
    "atMineExplosion",
    "b17Explosion",
    "bangaloreExplosion",
    "boatExplosion",
    "boforExplosion",
    "brestExplosion",
    "fakeExplosion",
    "faustExplosion2",
    "fleigExplosion",
    "goliathExplosion",
    "greyExplosion",
    "howitzerExplosion",
    "leuchtGrenadeExplosion",
    "medAPExplosion",
    "pakExplosion",
    "pantherExplosion",
    "pantherWPExplosion",
    "precisionExplosion",
    "pumaExplosion",
    "pzExplosion",
    "rocketExplosion",
    "shrekExplosion",
    "snapExplosion",
    "stuartExplosion",
    "stugExplosion",
    "stukaExplosion",
    "tigerExplosion",
    "tntExplosion",
    "v1Explosion",
];

/// The tag of one of the game's explosions, by a preset's name or the tag.
pub fn game_explosion(name: &str) -> Option<&'static str> {
    explosion_preset(name)
        .map(|(_, t)| t)
        .or_else(|| OTHER_EXPLOSIONS.iter().copied().find(|t| *t == name))
}

/// The names of all the game's explosions, for a message.
pub fn explosion_names() -> String {
    let short = EXPLOSION_PRESETS.iter().map(|(n, _)| *n);
    let all: Vec<&str> = short.chain(OTHER_EXPLOSIONS.iter().copied()).collect();
    all.join(", ")
}

/// A preset by its name or by the game's tag: (name, tag).
fn explosion_preset(name: &str) -> Option<(&'static str, &'static str)> {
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
    use super::{AmmoMode, Casing, CountsAs, Look, Tracer, WhenEmpty};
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
        casing: Some(Look::Game(if shotgun {
            Casing::ShotgunShell
        } else if at {
            Casing::BigShell
        } else if smg {
            Casing::SmallShell
        } else {
            Casing::Shell
        })),
        pellets: Some(shotgun),
        tracer: Some(Look::Game(if at { Tracer::Heavy } else { Tracer::Normal })),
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
        cost: None,
        ..Default::default()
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

/// The game's sounds, one per line, tab-separated: name, `single` or `pool`, folder, files, the
/// counts the code picks from (comma-separated), the functions that play it (comma-separated).
/// A pool is a numbered set (`contact` for `contact1` to `contact35`). Written by
/// `tools/gen_vanilla_sounds.py` from the game's sources; `vanilla_sounds_match_the_decompile`
/// checks it.
pub const SOUNDS: &str = include_str!("vanilla_sounds.txt");

/// A sound the game loads: one global, or a numbered set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSound {
    pub name: &'static str,
    /// A numbered set (`name1`, `name2` ...) the code picks from at random.
    pub pool: bool,
    /// The game folder its files are in (`sounds/vo/allied`).
    pub folder: &'static str,
    pub files: u32,
    /// The counts the code picks from: fewer than `files` means some are never played.
    pub rolled: Vec<u32>,
    /// The functions that play it (`ai.lua:soldierAI`); empty when the game plays it by a name
    /// it builds (a weapon's sound, by its tag).
    pub played: Vec<&'static str>,
    /// Its game file's name without the extension; a set's, the part before the number
    /// (`fs_` for `enemyFJ`, loaded from `fs_1.wav` on).
    pub file: &'static str,
}

/// Every sound the game loads, in name order.
pub fn game_sounds() -> &'static [GameSound] {
    static LIST: std::sync::OnceLock<Vec<GameSound>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let list = |s: &'static str| -> Vec<&'static str> {
            s.split(',').filter(|x| !x.is_empty()).collect()
        };
        SOUNDS
            .lines()
            .filter_map(|l| {
                let f: Vec<&'static str> = l.split('\t').collect();
                (f.len() == 7).then(|| GameSound {
                    name: f[0],
                    pool: f[1] == "pool",
                    folder: f[2],
                    files: f[3].parse().unwrap_or(1),
                    rolled: list(f[4]).iter().filter_map(|n| n.parse().ok()).collect(),
                    played: list(f[5]),
                    file: f[6],
                })
            })
            .collect()
    })
}

/// The game's sound or numbered set of this name.
pub fn game_sound(name: &str) -> Option<&'static GameSound> {
    game_sounds().iter().find(|s| s.name == name)
}

/// Whether the game has a sound of this name: a single sound, a numbered set, or one of a
/// set's numbers (`contact7`).
pub fn is_game_sound(name: &str) -> bool {
    if game_sound(name).is_some() {
        return true;
    }
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, n) = name.split_at(name.len() - digits);
    digits > 0
        && n.parse::<u32>()
            .is_ok_and(|n| game_sound(prefix).is_some_and(|s| s.pool && n >= 1 && n <= s.files))
}

/// The numbered sets whose bare name is a sound of its own too (`springfieldSound.wav` beside
/// `springfieldSound1` to `3`).
const SETS_WITH_A_SINGLE: &[&str] = &["flamerSound", "springfieldSound"];

/// Whether the game loads one sound under exactly this name, as a weapon's `sound` needs: a
/// set's bare name (`garand`) is none, its numbers are.
pub fn is_single_sound(name: &str) -> bool {
    SETS_WITH_A_SINGLE.contains(&name)
        || (is_game_sound(name) && game_sound(name).is_none_or(|s| !s.pool))
}

/// The side whose soldiers speak a voice line: the Allies' (`sounds/vo/allied`, and the French
/// resistance's `vo/frenchies`, who fight with them) or the Germans' (`vo/axis`). None for any
/// other sound. A set's number (`contact7`) is its set's.
pub fn sound_side(name: &str) -> Option<Side> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let s = game_sound(name).or_else(|| game_sound(base).filter(|s| s.pool))?;
    match s.folder {
        "sounds/vo/allied" | "sounds/vo/frenchies" => Some(Side::Allied),
        "sounds/vo/axis" => Some(Side::Axis),
        _ => None,
    }
}

/// The game's sounds nearest a name it doesn't have, at most five: the same name in other
/// letter case, then names that start with it, then names it starts with.
pub fn near_sounds(name: &str) -> Vec<&'static str> {
    let low = name.to_ascii_lowercase();
    let mut out: Vec<&'static str> = Vec::new();
    let all = game_sounds();
    let mut add = |pred: &dyn Fn(&str) -> bool| {
        for s in all {
            if out.len() < 5 && !out.contains(&s.name) && pred(&s.name.to_ascii_lowercase()) {
                out.push(s.name);
            }
        }
    };
    add(&|n| n == low);
    if low.len() >= 3 {
        add(&|n| n.starts_with(&low));
        add(&|n| n.len() >= 3 && low.starts_with(n));
    }
    out
}

/// The images the game loads, by their global name, one per line (`tools/gen_vanilla_images.py`
/// writes it from the game's sources, its numbered sets spelled out).
pub const IMAGES: &str = include_str!("vanilla_images.txt");

fn image_set() -> &'static std::collections::HashSet<&'static str> {
    static SET: std::sync::OnceLock<std::collections::HashSet<&'static str>> =
        std::sync::OnceLock::new();
    SET.get_or_init(|| IMAGES.lines().filter(|l| !l.is_empty()).collect())
}

/// Whether the game has an image of this global name.
pub fn is_image(name: &str) -> bool {
    // The window icon, which the game keeps under a name but never draws.
    image_set().contains(name) || name == "icone"
}

/// The game's images nearest a name it doesn't have, at most five: the same name in other
/// letter case, then a slip of one or two letters, then names that start with it (shortest
/// first: `jeep` gives `jeepBody`, `jeepDriver` ...).
pub fn near_images(name: &str) -> Vec<&'static str> {
    let low = name.to_ascii_lowercase();
    let mut all: Vec<&'static str> = image_set().iter().copied().collect();
    all.sort_unstable();
    let mut out: Vec<&'static str> = Vec::new();
    let push = |n: &'static str, out: &mut Vec<&'static str>| {
        if out.len() < 5 && !out.contains(&n) {
            out.push(n);
        }
    };
    for n in &all {
        if n.to_ascii_lowercase() == low {
            push(n, &mut out);
        }
    }
    // A slip of one letter in a name of 5 or more, two in one of 8 or more.
    let slip = match name.len() {
        0..=4 => 0,
        5..=7 => 1,
        _ => 2,
    };
    let mut slips: Vec<(usize, &'static str)> = all
        .iter()
        .filter(|n| n.len().abs_diff(name.len()) <= 2)
        .map(|n| (edit_distance(&n.to_ascii_lowercase(), &low), *n))
        .filter(|(d, _)| *d > 0 && *d <= slip)
        .collect();
    slips.sort();
    for (_, n) in slips {
        push(n, &mut out);
    }
    let mut longer: Vec<&'static str> = all
        .iter()
        .filter(|n| n.len() > name.len() && n.to_ascii_lowercase().starts_with(&low))
        .copied()
        .collect();
    longer.sort_by_key(|n| (n.len(), *n));
    for n in longer {
        push(n, &mut out);
    }
    out
}

/// How many letters to change, add or take out to get from one to the other.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The words for an image name the game doesn't have: `the game has no image "x" (near: a, b)`.
pub fn no_such_image(name: &str) -> String {
    let near = near_images(name);
    if near.is_empty() {
        format!("the game has no image \"{name}\"")
    } else {
        format!(
            "the game has no image \"{name}\" (near: {})",
            near.join(", ")
        )
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    /// Every unit frame the faction code knows is an image of the game.
    #[test]
    fn every_unit_frame_is_an_image() {
        for side in [Side::Allied, Side::Axis] {
            for (variant, tag) in variants(side) {
                // A unit the game has no tag for is drawn with its fallback's images.
                let tag = fallback_unit(side, variant).unwrap_or(tag);
                for frame in frames(side, variant) {
                    let name = format!("{tag}_{frame}");
                    assert!(is_image(&name), "{name}");
                }
            }
        }
    }
}
