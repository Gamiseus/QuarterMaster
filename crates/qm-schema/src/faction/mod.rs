//! Faction mods: a `faction.toml` that lets an army take over the Allied or German side.
//!
//! [`load_faction`] reads and checks the file against the mod folder, and returns a
//! [`ResolvedFaction`]: everything the game-side runtime needs, with every file found and every
//! text string worked out. QuarterMaster's loader turns that into Lua (see `qm-core`).
//!
//! Design: `docs/specs/2026-11-07-faction-framework-design.md`.

pub mod bodies;
pub mod campaign;
pub mod civilians;
pub mod formations;
pub mod ground;
pub mod hud;
pub mod looks;
pub mod maps;
pub mod modes;
pub mod resources;
pub mod scenes;
pub mod soldiers;
pub mod vanilla;
pub mod waves;

pub use campaign::{CampaignDef, MapDef, ResolvedCampaign, ResolvedMap, ResolvedWhere, Where};
pub use civilians::{CiviliansDef, ResolvedCivilians};
pub use looks::{BeamDef, GunLook, Look, LookDef};
pub use resources::ResourceDef;
pub use waves::{ResolvedWave, WaveDef};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::manifest::{DiagnosticSeverity, ManifestDiagnostic};

/// File name QuarterMaster looks for at a mod's root.
pub const FACTION_FILE: &str = "faction.toml";
/// The schema version this build reads.
pub const FACTION_SCHEMA_VERSION: u32 = 1;
/// The editor schema (`#:schema` target) for `faction.toml`.
pub const FACTION_JSON_SCHEMA: &str = include_str!("../../../../schemas/faction.schema.json");

/// [`FACTION_JSON_SCHEMA`] with the tables `qm.toml` has too as the code has them: what the build
/// writes.
pub fn faction_json_schema() -> String {
    let shared = [
        ("bodies", bodies::bodies_schema()),
        ("soldiers", soldiers::soldiers_schema()),
    ];
    let mut out = String::with_capacity(FACTION_JSON_SCHEMA.len());
    for line in FACTION_JSON_SCHEMA.split_inclusive('\n') {
        let found = shared
            .iter()
            .find(|(key, _)| line.starts_with(&format!("    \"{key}\": {{")));
        match found {
            Some((key, schema)) => out.push_str(&format!("    \"{key}\": {schema},\n")),
            None => out.push_str(line),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// File format
// ---------------------------------------------------------------------------------------------

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Allied,
    Axis,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Allied => "allied",
            Side::Axis => "axis",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::Allied => "Allies",
            Side::Axis => "Germans",
        }
    }

    pub fn other(self) -> Side {
        match self {
            Side::Allied => Side::Axis,
            Side::Axis => Side::Allied,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionFile {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub replaces: Side,
    pub side_name: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub units: BTreeMap<String, UnitDef>,
    #[serde(default)]
    pub weapons: Vec<WeaponDef>,
    #[serde(default)]
    pub spawn_swap: BTreeMap<String, String>,
    /// The Standardization battle condition's weapons, for the faction's Allied soldiers.
    pub standard_issue: Option<StandardIssueDef>,
    #[serde(default)]
    pub pools: BTreeMap<String, PoolEdit>,
    #[serde(default)]
    pub classes: BTreeMap<String, ClassDef>,
    pub names: Option<NamesDef>,
    pub voices: Option<VoicesDef>,
    #[serde(default)]
    pub text: BTreeMap<String, String>,
    /// Text the game draws, replaced where it is drawn (`"OMAHA BEACH" = "KURSK"`).
    #[serde(default)]
    pub strings: BTreeMap<String, StringEdit>,
    #[serde(default)]
    pub sprites: BTreeMap<String, SpriteEntry>,
    #[serde(default)]
    pub sounds: BTreeMap<String, String>,
    /// A sound of the faction's, one file or a weighted set, in place of game sounds.
    #[serde(default)]
    pub sound_lines: BTreeMap<String, crate::sounds::SoundLine>,
    #[serde(default)]
    pub vehicles: Vec<VehicleDef>,
    #[serde(default)]
    pub vehicle_variants: Vec<VehicleVariantDef>,
    #[serde(default)]
    pub explosions: Vec<ExplosionDef>,
    #[serde(default)]
    pub ordnance: Vec<OrdnanceDef>,
    /// Launchers drawn over the soldier, in the frames that have a hold point.
    #[serde(default)]
    pub launchers: BTreeMap<String, LauncherDef>,
    #[serde(default)]
    pub skills: Vec<SkillDef>,
    pub ranks: Option<RanksDef>,
    pub intro: Option<IntroDef>,
    #[serde(default)]
    pub weapon_kinds: BTreeMap<String, WeaponKindDef>,
    /// Named soldier modifiers: weapons, kinds, skills and classes give them.
    #[serde(default)]
    pub buffs: BTreeMap<String, BuffDef>,
    /// Perks a promoted soldier can draw: the game's changed, and new ones.
    #[serde(default)]
    pub perks: BTreeMap<String, PerkDef>,
    /// Commander abilities the player is offered: the game's changed, and new ones.
    #[serde(default)]
    pub abilities: BTreeMap<String, AbilityDef>,
    /// Battle conditions drawn for a Campaign battle: the game's changed, and new ones.
    #[serde(default)]
    pub conditions: BTreeMap<String, ConditionDef>,
    /// The Campaign's maps: the builder of its steps, snow, images while a map holds.
    pub campaign: Option<CampaignDef>,
    /// The enemy's soldiers and vehicles by Classic wave and Campaign battle: an Axis faction's.
    #[serde(default)]
    pub waves: Vec<WaveDef>,
    /// People of neither side on the battle map, while the faction is played.
    #[serde(default)]
    pub civilians: Vec<CiviliansDef>,
    /// Amounts kept for each soldier or for the commander, which costs and drains take.
    #[serde(default)]
    pub resources: BTreeMap<String, ResourceDef>,
    /// A unit's size in play, how easily it is hit and what cover does for it.
    #[serde(default)]
    pub bodies: BTreeMap<String, bodies::BodyDef>,
    /// What a unit's soldiers are made with: health, skill, speed and the rest.
    #[serde(default)]
    pub soldiers: BTreeMap<String, soldiers::SoldierDef>,
    /// The Allied side, when the file `replaces` the Axis: that side's own keys.
    pub allied: Option<SideHalf>,
    /// The Axis side, when the file `replaces` the Allies: that side's own keys.
    pub axis: Option<SideHalf>,
    pub hooks: Option<HooksDef>,
}

/// A `[strings]` entry: the new text, or a table with it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum StringEdit {
    To(String),
    Rule(StringRule),
}

/// What a drawn text becomes: `to` everywhere it appears in a text, or with `whole` only a
/// text that is exactly the key.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StringRule {
    pub to: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

/// `[strings]`, checked: an empty key is refused, a short one replaced inside every text is
/// worth a warning.
pub fn check_strings(
    strings: &BTreeMap<String, StringEdit>,
) -> (BTreeMap<String, StringRule>, Vec<ManifestDiagnostic>) {
    let mut out = BTreeMap::new();
    let mut diags = Vec::new();
    for (from, edit) in strings {
        let rule = match edit {
            StringEdit::To(to) => StringRule {
                to: to.clone(),
                whole: false,
            },
            StringEdit::Rule(r) => r.clone(),
        };
        if from.is_empty() {
            diags.push(ManifestDiagnostic::error(
                "strings: an empty text can't be replaced.",
            ));
            continue;
        }
        if !rule.whole && from.chars().count() < 3 {
            diags.push(ManifestDiagnostic::warning(format!(
                "strings.\"{from}\": replaced inside every text the game draws; a short text like this is in many of them. Use {{ to = \"...\", whole = true }} to replace only a text that is exactly this."
            )));
        }
        out.insert(from.clone(), rule);
    }
    (out, diags)
}

/// `[allied]` or `[axis]`: the other side of the game, in the same file. Only the keys that
/// belong to one side; what both sides share (weapons, ordnance, images, text ...) is at the
/// top level.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideHalf {
    /// This side's own id, where a side is named: the profile's faction pick, the save, the
    /// faction view other mods read. Defaults to the faction's `id`, which names the entries
    /// both sides share.
    pub id: Option<String>,
    /// Defaults to the faction's `name`.
    pub name: Option<String>,
    pub side_name: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub units: BTreeMap<String, UnitDef>,
    #[serde(default)]
    pub spawn_swap: BTreeMap<String, String>,
    #[serde(default)]
    pub classes: BTreeMap<String, ClassDef>,
    pub names: Option<NamesDef>,
    pub voices: Option<VoicesDef>,
    #[serde(default)]
    pub vehicles: Vec<VehicleDef>,
    #[serde(default)]
    pub vehicle_variants: Vec<VehicleVariantDef>,
    #[serde(default)]
    pub skills: Vec<SkillDef>,
    pub ranks: Option<RanksDef>,
    pub intro: Option<IntroDef>,
}

/// The keys that are the whole faction's, not one side's: not allowed inside a half.
pub const SHARED_KEYS: &[&str] = &[
    "schema",
    "id",
    "replaces",
    "weapons",
    "weapon_kinds",
    "standard_issue",
    "buffs",
    "perks",
    "abilities",
    "conditions",
    "resources",
    "bodies",
    "soldiers",
    "pools",
    "text",
    "strings",
    "sprites",
    "sounds",
    "sound_lines",
    "explosions",
    "ordnance",
    "launchers",
    "hooks",
    "allied",
    "axis",
];

/// `[intro]`: the words of the game's opening.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntroDef {
    /// The date on the landing's opening card, or on black as a first battle on another map
    /// starts (the game's "June 6, 1944"). The Allies' only.
    pub date: Option<String>,
    /// The unit line under it (the game's "Company C, 116th Regiment, 29th Division"). The
    /// Allies' only.
    pub unit: Option<String>,
    /// Lines shown under the game's opening logo as it starts, fading with it.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The war's years, in place of the game's 1944 and 1945 on a fallen soldier's text and in
    /// the memorial: `[2016]`, or `[2016, 2017]` for the second from the game's late sectors on.
    /// The Allies' only.
    pub years: Option<Vec<i64>>,
}

/// A `[sprites]` entry: an image file, or a table with the file and the size it is shown at.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SpriteEntry {
    File(String),
    Table(SpriteTable),
}

impl SpriteEntry {
    /// The image file, when the entry replaces the image.
    pub fn file(&self) -> Option<&str> {
        match self {
            SpriteEntry::File(f) => Some(f),
            SpriteEntry::Table(t) => t.file.as_deref(),
        }
    }
}

/// `rank_1 = { file = "misc/rank_1.png", size = [18, 22] }`: the file (or none, to size the
/// game's own image), one of `size`, `scale` and `like`, and a place inside the box
/// (`offset`, `rotate`, `flip`, `draw_size`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteTable {
    pub file: Option<String>,
    pub size: Option<[f64; 2]>,
    pub scale: Option<f64>,
    pub like: Option<String>,
    /// Moves the image, in the game's pixels, right and down.
    pub offset: Option<[f64; 2]>,
    /// Turns it about its middle, in degrees clockwise.
    pub rotate: Option<f64>,
    /// Mirrors it about its middle: "x", "y" or "xy".
    pub flip: Option<String>,
    /// Draws the picture at this size inside its box, in the game's pixels.
    pub draw_size: Option<[f64; 2]>,
    /// A new image of the mod's, not one of the game's: the check doesn't look for the name
    /// among the game's images.
    #[serde(default)]
    pub new: bool,
    /// Images a map object drawn with this image may have instead, one picked for each object
    /// as it first appears.
    #[serde(default)]
    pub variants: Vec<SpriteVariant>,
    /// The game's own image's chance against the variants (0: every object gets a variant).
    pub weight: Option<f64>,
}

/// One image a map object may be drawn with in place of the game's: `[sprites] car =
/// { variants = [{ file = "props/sedan.png", destroyed = "props/sedan_burnt.png" }] }`. A
/// building takes `floor` and `roof` in place of `file`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteVariant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roof: Option<String>,
    /// The image it leaves when a blast destroys it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destroyed: Option<String>,
    /// Its chance against the others (1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Where in the Campaign it can be picked.
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub r#where: Option<Where>,
}

/// `[ranks]`: the rank names the game shows on soldiers of the faction's side.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RanksDef {
    /// Ranks 0 to 3 of a soldier (the game's Private to Sergeant).
    pub soldier: Option<Vec<String>>,
    /// Ranks 0 to 3 of an officer (the game's Second Lieutenant to Major).
    pub officer: Option<Vec<String>>,
    /// A soldier with no rank yet (the game's Recruit); the first soldier rank unless set.
    pub recruit: Option<String>,
    /// An officer with no rank yet (the game's Cadet); the first officer rank unless set.
    pub cadet: Option<String>,
    /// The sergeant hero's title (the game's Sarge): his name, and the word in the game's lines
    /// about him. The Allies' only.
    pub sarge: Option<String>,
    /// The combat skill a soldier gains at promotion to rank 1, 2 and 3 (the game's 5, 10, 15).
    /// The Allies' only.
    pub promotion_skill: Option<Vec<i64>>,
}

/// `[[skills]]`: a class skill changed, replaced, moved, removed or added.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillDef {
    pub class: String,
    /// 1 to 3: the class's own skills; 4 and up: new ones.
    pub slot: u32,
    pub name: Option<String>,
    pub description: Option<String>,
    /// The skill's icon: an image file.
    pub icon: Option<String>,
    pub cooldown: Option<f64>,
    /// The skill level it comes with.
    pub unlock: Option<u32>,
    /// A game skill: `2` (the class's own) or `"light:3"` (any class's).
    pub game: Option<SkillGame>,
    /// An `[[ordnance]]` id of this faction.
    pub ordnance: Option<String>,
    #[serde(default)]
    pub remove: bool,
    /// The icon drawn on the game's blank skill button.
    #[serde(default)]
    pub backdrop: bool,
    /// With `ordnance`: its sprite, on the game's blank skill button, is the icon.
    #[serde(default)]
    pub sprite_icon: bool,
    /// The skill gives this buff: to the soldier, or with `buff_radius` to the soldiers near him.
    pub buff: Option<BuffRef>,
    pub buff_radius: Option<f64>,
    /// With `buff_radius`: "allies" (the default), "enemies", "squad" (the player's soldiers) or "all".
    pub buff_targets: Option<String>,
    /// What using it costs: `{ <resource> = n }`, from the soldier's resources.
    pub cost: Option<BTreeMap<String, f64>>,
}

/// `game = 2` or `game = "light:3"`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SkillGame {
    Slot(u32),
    Named(String),
}

/// `[[explosions]]`: an explosion on one of the game's own, with numbers changed.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplosionDef {
    /// Its name; none for one that `replaces` the game's.
    #[serde(default)]
    pub id: String,
    /// One of the game's explosions, by name or tag: this entry's numbers in place of its own,
    /// wherever the game makes it.
    pub replaces: Option<String>,
    pub based_on: Option<String>,
    pub size: Option<f64>,
    pub at_radius: Option<f64>,
    pub at_damage: Option<f64>,
    pub blast_radius: Option<f64>,
    pub blast_damage: Option<f64>,
    pub demo_radius: Option<f64>,
    pub frag_radius: Option<f64>,
    pub frag_damage: Option<f64>,
    pub morale_hit: Option<f64>,
    pub stun_range: Option<f64>,
    pub stun_time: Option<f64>,
    pub crater: Option<f64>,
    /// No blast, smoke, fire or crater: only the soldier within `frag_radius` (8 unless set) of
    /// where it lands takes `frag_damage` (an arrow, a musket ball).
    #[serde(default)]
    pub impact: bool,
    /// With `impact`: every soldier within `frag_radius` of the line from the one who fired it
    /// to where it lands takes the damage (a cannon's round shot).
    #[serde(default)]
    pub solid_shot: bool,
}

/// `[[ordnance]]`: a grenade, rifle grenade, mortar, barrage, air strike or supply drop of the faction's own.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdnanceDef {
    /// The faction's own ordnance; empty for a reskin.
    #[serde(default)]
    pub id: String,
    /// One of the game's grenades (`contact_frag`, `stick_frag`, ...) to draw and describe
    /// with the faction's files instead of adding a new one. Takes `sprite`, `pack_sprite`,
    /// `loot_sprite` and `description`.
    pub reskin: Option<String>,
    /// A reskin: the image on a soldier who carries it.
    pub pack_sprite: Option<String>,
    /// A reskin: the image of its loot on the ground.
    pub loot_sprite: Option<String>,
    /// `"thrown"` (a hand grenade, the default), `"rifle"` (a rifle grenade), `"launcher"` (a
    /// launcher's round, fired as the game's bazooka), `"mortar"` (a soldier's mortar rounds),
    /// `"artillery"` (a barrage), `"airstrike"` (a plane's run), `"drop"` (a supply crate by
    /// parachute), `"loiter"` (a drone) or `"lands"` (an aircraft that lands).
    pub kind: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Required for a thrown or rifle grenade; a mortar round or a shell shows only its blast.
    pub sprite: Option<String>,
    pub explosion: Option<String>,
    pub range: Option<f64>,
    pub cooldown: Option<f64>,
    pub tension: Option<f64>,
    /// A thrown grenade: how fast it turns in the air (the frag's is 0.1 to 1 at random); 0
    /// flies pointing the way it was thrown.
    pub spin: Option<f64>,
    /// A thrown grenade: it goes off where it lands, as an impact fuse, instead of bouncing.
    #[serde(default)]
    pub impact: bool,
    pub skill: Option<OrdnanceSkill>,
    /// A thrown or rifle grenade: how fast it flies (the game's grenades fly at 500, its
    /// contact grenade at 600).
    pub speed: Option<f64>,
    /// A launcher: the soldier's own frames while he aims and fires it, `<pose>_bazooka` and
    /// `<pose>_bazookaFired`, where his unit, variant or class look has them.
    pub pose: Option<String>,
    /// What of the game's it stands in for: one of `vanilla::GAME_ORDNANCE`'s names, a list of
    /// them, or a table of name = side.
    pub replaces: Option<Replaces>,
    /// Whose, for a `replaces` name or list: `"allied"`, `"axis"` or `"both"`; the sides the
    /// faction holds unless set.
    pub sides: Option<SideWord>,
    // The keys from before `replaces` (2.2.0): `true` stands in for that one, for the sides the
    // faction holds.
    #[serde(default)]
    pub replaces_frag: bool,
    #[serde(default)]
    pub replaces_rifle_grenade: bool,
    /// A mortar's rounds per use, an artillery barrage's shells, or the rounds a guided one
    /// sends when it is called in.
    pub shots: Option<u32>,
    /// How far each round or shell lands from the last spot.
    pub spread: Option<f64>,
    /// A barrage, an air strike or a drop: seconds from the call to the first shell, hit or
    /// plane (the game's wait, at random, unless set).
    pub delay: Option<f64>,
    /// A barrage or an air strike: seconds between its shells or hits.
    pub interval: Option<f64>,
    #[serde(default)]
    pub replaces_mortar: bool,
    #[serde(default)]
    pub replaces_artillery: bool,
    /// An air strike's or a drop's plane: an image file.
    pub plane: Option<String>,
    /// A drop: the game's loot names its crate holds.
    pub contents: Option<Vec<String>>,
    /// A thrown or rifle grenade: seconds after the throw it flies through walls.
    pub wall_immune: Option<f64>,
    /// A thrown or rifle grenade: percent chance to go through a wall into a building instead
    /// of bouncing off; once in, it bounces back in off the walls.
    pub wall_pass: Option<f64>,
    /// `[near, far]`: the full wall_pass up to near, none from far.
    pub wall_pass_range: Option<[f64; 2]>,
    /// A thrown or rifle grenade: how far off a throw lands, as a share of its distance; or
    /// `[a soldier with no experience, one with 100]`.
    pub scatter: Option<Scatter>,
    /// What its explosion does to a vehicle: a multiplier by vehicle variant, tag or armour
    /// level (`armor_1` ...), or `default`; 1 is the explosion's own damage.
    pub vehicle_damage: Option<BTreeMap<String, f64>>,
    /// A thrown or rifle grenade that steers itself onto an enemy near where it was aimed; for
    /// a drone, how it dives.
    pub guided: Option<GuidedDef>,
    /// A drone (`kind = "loiter"`): seconds it circles the spot before it dives.
    pub loiter: Option<f64>,
    /// A drone: how far from the spot it circles.
    pub radius: Option<f64>,
    /// A drone: a grenade it drops on the spot instead of diving: `{ id, count, every }`.
    pub drops: Option<DropsDef>,
    /// A drone: the hits that bring it down.
    pub health: Option<f64>,
    /// A drone: each enemy soldier in range's chance in 100, each second, to hit it.
    pub shot_chance: Option<f64>,
    /// An aircraft (`kind = "lands"`): seconds it hovers over the spot (or stands on it, with
    /// `land`) before it flies back out.
    pub hover: Option<f64>,
    /// An aircraft: it sets down on the spot instead of hovering over it.
    #[serde(default)]
    pub land: bool,
    /// An aircraft: `[width, height]` it is drawn at, in game pixels (its image's own size).
    pub size: Option<[f64; 2]>,
    /// An aircraft: the soldiers it brings, `[{ unit, class, count }]`.
    #[serde(default)]
    pub soldiers: Vec<ReinforcementDef>,
    /// An aircraft: the supply crates it puts down (1 when it has `contents`), each holding
    /// `shots` items.
    pub cargo: Option<u32>,
    /// An aircraft: the player's soldiers near the spot it heals, `{ amount, radius }`.
    pub heal: Option<HealDef>,
    /// An aircraft: an image file, the wreck it leaves when it is shot down.
    pub wreck: Option<String>,
    /// An aircraft: images drawn on it, such as a rotor (`file`, `size`, `offset`, `pivot`,
    /// `spin`).
    pub overlays: Option<Vec<OverlayDef>>,
    #[serde(default)]
    pub replaces_bombing: bool,
    #[serde(default)]
    pub replaces_strafing: bool,
    #[serde(default)]
    pub replaces_drop: bool,
}

/// `guided`: `true` for every default, or a table.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum GuidedDef {
    On(bool),
    Keys(GuidedKeys),
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidedKeys {
    /// The most it turns, in degrees a second.
    pub turn_rate: Option<f64>,
    /// How far from where it was aimed it looks for a target.
    pub seek: Option<f64>,
    /// `vehicles`, `soldiers` or `both`.
    pub targets: Option<String>,
    /// It dives onto the target, so a vehicle's glancing blows never turn it aside.
    #[serde(default)]
    pub top_attack: bool,
}

/// A drone's `drops`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropsDef {
    /// A thrown or rifle `[[ordnance]]` id: the mod's own, or another mod's full id.
    pub id: String,
    /// How many it drops (1).
    pub count: Option<u32>,
    /// Seconds between them (2).
    pub every: Option<f64>,
}

/// A drone's `drops`, its id in full.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedDrops {
    pub id: String,
    pub count: u32,
    pub every: f64,
}

/// A drone's own keys, checked; the runtime fills in what is unset.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedDrone {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loiter: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drops: Option<ResolvedDrops>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot_chance: Option<f64>,
}

/// A drone's numbers when they are unset: loiter seconds, radius, speed, health, shot chance.
pub const DRONE_DEFAULTS: (f64, f64, f64, u32, f64) = (20.0, 150.0, 150.0, 1, 2.0);

/// Checks a drone's keys. `prefix` makes a local `drops` id full; `all` is the file's
/// ordnance, where a local id must be a thrown or rifle grenade. None when one has an error.
pub fn resolve_drone(
    label: &str,
    g: &OrdnanceDef,
    prefix: &str,
    all: &[OrdnanceDef],
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedDrone> {
    let mut ok = true;
    let mut err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
        ok = false;
    };
    if g.loiter
        .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 600.0)
    {
        err(
            diags,
            format!("{label}.loiter: seconds it circles, more than 0 and no more than 600."),
        );
    }
    if g.radius
        .is_some_and(|v| !v.is_finite() || !(20.0..=1000.0).contains(&v))
    {
        err(
            diags,
            format!("{label}.radius: how far from the spot it circles, from 20 to 1000."),
        );
    }
    let health = match g.health {
        Some(h) if !h.is_finite() || h.fract() != 0.0 || !(1.0..=100.0).contains(&h) => {
            err(
                diags,
                format!(
                    "{label}.health: the hits that bring it down, a whole number from 1 to 100."
                ),
            );
            None
        }
        Some(h) => Some(h as u32),
        None => None,
    };
    if g.shot_chance
        .is_some_and(|v| !v.is_finite() || !(0.0..=100.0).contains(&v))
    {
        err(
            diags,
            format!("{label}.shot_chance: a chance in 100, from 0 to 100."),
        );
    }
    let mut drops = None;
    if let Some(d) = &g.drops {
        let count = d.count.unwrap_or(1);
        if !(1..=50).contains(&count) {
            err(diags, format!("{label}.drops.count: from 1 to 50."));
        }
        let every = d.every.unwrap_or(2.0);
        if !every.is_finite() || every <= 0.0 || every > 600.0 {
            err(
                diags,
                format!(
                    "{label}.drops.every: seconds between them, more than 0 and no more than 600."
                ),
            );
        }
        let id = if d.id.contains(':') {
            Some(d.id.clone())
        } else {
            match all.iter().find(|o| o.reskin.is_none() && o.id == d.id) {
                Some(o) if matches!(o.kind.as_deref().unwrap_or("thrown"), "thrown" | "rifle") => {
                    Some(format!("{prefix}:{}", d.id))
                }
                Some(o) => {
                    err(diags, format!(
                        "{label}.drops: \"{}\" is a {} ordnance; a drone drops a thrown or rifle grenade.",
                        d.id,
                        o.kind.as_deref().unwrap_or("thrown")
                    ));
                    None
                }
                None => {
                    err(diags, format!(
                        "{label}.drops: there is no [[ordnance]] \"{}\" here; name one of this file's, or another mod's by its full id (<mod id>:<id>).",
                        d.id
                    ));
                    None
                }
            }
        };
        if let Some(id) = id {
            drops = Some(ResolvedDrops { id, count, every });
        }
        if g.loiter.is_some() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}: loiter is how long a drone circles before it dives; one with drops drops them and flies home. loiter is left out."
            )));
        }
    }
    ok.then(|| ResolvedDrone {
        loiter: if g.drops.is_some() { None } else { g.loiter },
        radius: g.radius,
        drops,
        health,
        shot_chance: g.shot_chance,
    })
}

/// An aircraft's own keys, checked; the runtime fills in what is unset. Its wreck and
/// overlays are files the caller resolves.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedAircraft {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub land: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub soldiers: Vec<ReinforcementDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cargo: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heal: Option<HealDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wreck: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<ResolvedOverlay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot_chance: Option<f64>,
}

/// An aircraft's numbers when they are unset: speed, hover seconds, health, shot chance.
pub const AIRCRAFT_DEFAULTS: (f64, f64, u32, f64) = (150.0, 8.0, 6, 2.0);

/// The keys only an aircraft (`kind = "lands"`) takes.
pub const AIRCRAFT_KEYS: &str = "hover, land, size, soldiers, cargo, heal, wreck and overlays";

/// Checks an aircraft's keys (all but its files). `sides` are the sides that may call it in:
/// its soldiers are units of one of them. None when one has an error.
pub fn resolve_aircraft(
    label: &str,
    g: &OrdnanceDef,
    sides: &[Side],
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedAircraft> {
    let mut ok = true;
    let mut err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
        ok = false;
    };
    if g.hover
        .is_some_and(|v| !v.is_finite() || !(0.0..=600.0).contains(&v))
    {
        err(
            diags,
            format!("{label}.hover: seconds over the spot, from 0 to 600."),
        );
    }
    if g.size
        .is_some_and(|s| !s[0].is_finite() || !s[1].is_finite() || s[0] <= 0.0 || s[1] <= 0.0)
    {
        err(
            diags,
            format!("{label}.size: [width, height], both more than 0."),
        );
    }
    let health = match g.health {
        Some(h) if !h.is_finite() || h.fract() != 0.0 || !(1.0..=100.0).contains(&h) => {
            err(
                diags,
                format!(
                    "{label}.health: the hits that bring it down, a whole number from 1 to 100."
                ),
            );
            None
        }
        Some(h) => Some(h as u32),
        None => None,
    };
    if g.shot_chance
        .is_some_and(|v| !v.is_finite() || !(0.0..=100.0).contains(&v))
    {
        err(
            diags,
            format!("{label}.shot_chance: a chance in 100, from 0 to 100."),
        );
    }
    if g.cargo.is_some_and(|c| !(1..=10).contains(&c)) {
        err(
            diags,
            format!("{label}.cargo: the supply crates it puts down, from 1 to 10."),
        );
    }
    let mut heal = g.heal.clone();
    if let Some(h) = &mut heal {
        match &h.amount {
            Some(HealAmount::Word(w)) if w != "full" => err(
                diags,
                format!("{label}.heal.amount is \"full\" or health points, not \"{w}\"."),
            ),
            Some(HealAmount::Points(n)) if !(*n > 0.0 && *n <= 1000.0) => err(
                diags,
                format!("{label}.heal.amount is health points, more than 0 and up to 1000."),
            ),
            _ => {}
        }
        if h.radius.is_some_and(|r| !r.is_finite() || r <= 0.0) {
            err(
                diags,
                format!("{label}.heal.radius is a distance more than 0."),
            );
        }
        if h.at.take().is_some() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.heal.at: an aircraft heals around the spot it comes to; at is left out."
            )));
        }
        if !sides.contains(&Side::Allied) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.heal: an aircraft heals the player's soldiers, so the Axis's heals no one."
            )));
        }
    }
    let mut total = 0;
    for (i, e) in g.soldiers.iter().enumerate() {
        let at = format!("{label}.soldiers[{}]", i + 1);
        let count = e.count.unwrap_or(1);
        if !(1..=20).contains(&count) {
            err(diags, format!("{at}.count is from 1 to 20."));
        }
        total += count.max(0);
        if let Some(u) = &e.unit {
            if !sides.iter().any(|s| vanilla::spawn_tag(*s, u).is_some()) {
                let mut units: Vec<&str> = Vec::new();
                for s in sides {
                    units.extend(vanilla::spawn_units(*s));
                }
                let other = sides.len() == 1 && vanilla::variant_tag(sides[0].other(), u).is_some();
                let why = if other {
                    format!(
                        "a unit of the {}; this aircraft brings soldiers of the {}",
                        sides[0].other().label(),
                        sides[0].label()
                    )
                } else {
                    "not a unit".to_string()
                };
                err(
                    diags,
                    format!("{at}.unit: \"{u}\" is {why} ({}).", units.join(", ")),
                );
            }
        }
        if let Some(c) = &e.class {
            if !vanilla::is_spec(c) {
                let all: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
                err(
                    diags,
                    format!("{at}.class: \"{c}\" is not a class ({}).", all.join(", ")),
                );
            }
        }
    }
    if total > MOST_REINFORCEMENTS {
        err(
            diags,
            format!("{label}.soldiers: {total} soldiers; {MOST_REINFORCEMENTS} at most."),
        );
    }
    for (i, o) in g.overlays.iter().flatten().enumerate() {
        if o.follows.is_some()
            || o.layer.is_some()
            || o.when.is_some()
            || o.gun.is_some()
            || o.flash.is_some()
            || o.range.is_some()
            || o.turn_rate.is_some()
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.overlays[{i}]: follows, layer, when, gun, flash, range and turn_rate are for a vehicle's overlay; an aircraft's turns with it. They are left out."
            )));
        }
    }
    let cargo = g
        .cargo
        .or(g.contents.as_ref().filter(|c| !c.is_empty()).map(|_| 1));
    if g.soldiers.is_empty() && cargo.is_none() && heal.is_none() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: the aircraft carries nothing; give it soldiers, cargo (or contents) or heal."
        )));
    }
    ok.then(|| ResolvedAircraft {
        hover: g.hover,
        land: g.land,
        size: g.size,
        soldiers: g.soldiers.clone(),
        cargo: g.cargo,
        heal,
        wreck: None,
        overlays: Vec::new(),
        health,
        shot_chance: g.shot_chance,
    })
}

/// What a guided round goes for.
pub const GUIDED_TARGETS: &[&str] = &["vehicles", "soldiers", "both"];

/// A guided round's numbers when they are unset: turn rate, seek.
pub const GUIDED_DEFAULTS: (f64, f64) = (120.0, 250.0);

/// A guided round, checked, with its defaults filled in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedGuided {
    pub turn_rate: f64,
    pub seek: f64,
    pub targets: String,
    pub top_attack: bool,
}

/// Checks `guided`; None when it is off or has an error (reported).
pub fn resolve_guided(
    label: &str,
    g: &GuidedDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedGuided> {
    let keys = match g {
        GuidedDef::On(false) => return None,
        GuidedDef::On(true) => GuidedKeys::default(),
        GuidedDef::Keys(k) => k.clone(),
    };
    let mut ok = true;
    if let Some(r) = keys.turn_rate {
        if !r.is_finite() || r <= 0.0 || r > 3600.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.turn_rate: degrees a second, more than 0 and no more than 3600."
            )));
            ok = false;
        }
    }
    if let Some(r) = keys.seek {
        if !r.is_finite() || !(0.0..=5000.0).contains(&r) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.seek: how far from where it was aimed it looks, from 0 to 5000."
            )));
            ok = false;
        }
    }
    let targets = keys.targets.unwrap_or_else(|| "vehicles".into());
    if !GUIDED_TARGETS.contains(&targets.as_str()) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.targets: one of {}.",
            GUIDED_TARGETS.join(", ")
        )));
        ok = false;
    }
    if keys.top_attack && targets == "soldiers" {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: top_attack changes only how a vehicle is hit; a round for soldiers only never uses it."
        )));
    }
    ok.then(|| ResolvedGuided {
        turn_rate: keys.turn_rate.unwrap_or(GUIDED_DEFAULTS.0),
        seek: keys.seek.unwrap_or(GUIDED_DEFAULTS.1),
        targets,
        top_attack: keys.top_attack,
    })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdnanceSkill {
    pub class: String,
    pub slot: u32,
    /// Slot 4 only: the skill level it comes with (3, after the third, unless set).
    pub unlock: Option<u32>,
    /// The button's image. Unless set, a game slot keeps its own icon, and a new slot shows the
    /// game's icon for a called-in kind, else the blank skill button.
    pub icon: Option<String>,
    /// The icon drawn on the game's blank skill button.
    #[serde(default)]
    pub backdrop: bool,
    /// The grenade's sprite, on the game's blank skill button, is the icon.
    #[serde(default)]
    pub sprite_icon: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDef {
    pub folder: Option<String>,
    #[serde(default)]
    pub frames: BTreeMap<String, String>,
    pub copy_from: Option<String>,
    /// The game's art for this unit, not the faction's `base` frames it would fall back to.
    #[serde(default)]
    pub keep_game: bool,
    /// Each frame drawn at its file's own size, centred where the game's frame is, instead of
    /// in the game frame's box.
    #[serde(default)]
    pub own_size: bool,
    /// Other looks of the unit: each soldier is drawn with one of them, picked as he is first
    /// drawn and kept.
    #[serde(default)]
    pub variants: Vec<UnitVariantDef>,
    /// How often the unit comes as itself among its variants (0 unless set).
    pub weight: Option<f64>,
    /// Frame -> where its launcher is held, for `[launchers]`.
    #[serde(default)]
    pub hold: BTreeMap<String, HoldValue>,
}

/// `[[units.<unit>.variants]]`: another look of a unit.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitVariantDef {
    pub id: String,
    pub weight: Option<f64>,
    pub folder: Option<String>,
    #[serde(default)]
    pub frames: BTreeMap<String, String>,
    /// Where in the Campaign it comes.
    pub r#where: Option<campaign::Where>,
    /// Frame -> where its launcher is held; the unit's unless set.
    #[serde(default)]
    pub hold: BTreeMap<String, HoldValue>,
}

/// `[launchers.<id>]`: a launcher as held, drawn over the soldier in each frame that has a
/// hold point.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherDef {
    /// As he aims it.
    pub image: String,
    /// After the shot; `image` unless set.
    pub fired: Option<String>,
    /// The pixel of the image held at the hold point; its centre unless set.
    pub grip: Option<Vec<f64>>,
}

/// A hold point as written: `[x, y]` or `[x, y, turn]`, or `false` for none.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum HoldValue {
    Point(Vec<f64>),
    Off(bool),
}

/// A hold point, checked: `[x, y, turn]` (turn in degrees), or `false`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ResolvedHold {
    Point([f64; 3]),
    Off(bool),
}

/// `[launchers.<id>]`, checked, under the id the runtime knows it by (a launcher round's is
/// `<faction id>:<id>`).
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedLauncher {
    pub image: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fired: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grip: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LootSide {
    Allied,
    Axis,
    None,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponDef {
    pub reskin: Option<String>,
    pub tag: Option<String>,
    pub based_on: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub top_sprite: Option<String>,
    pub side_sprite: Option<String>,
    pub sound: Option<String>,
    /// How many of its shots are heard at once, the near ones first.
    pub sound_most: Option<i64>,
    pub mag_sprite: Option<String>,
    pub stats: Option<WeaponStats>,
    pub loot_side: Option<LootSide>,
    #[serde(default)]
    pub pools: Vec<String>,
    /// A `[weapon_kinds]` id: the weapon behaves as that kind says.
    pub kind: Option<String>,
    /// `boysRifle` or `pz39`: the weapon a soldier of this side gets when he picks up that
    /// game AT rifle as loot.
    pub replaces_pickup: Option<String>,
    // Behaviour properties, over the kind's (see `WeaponBehaviour`).
    pub ammo: Option<AmmoMode>,
    pub when_empty: Option<WhenEmpty>,
    pub casing: Option<Look<Casing>>,
    pub pellets: Option<bool>,
    pub tracer: Option<Look<Tracer>>,
    pub miss_morale: Option<bool>,
    pub breaks_trees: Option<bool>,
    pub heavy_hits: Option<bool>,
    pub vehicle_burst: Option<String>,
    pub gibs: Option<bool>,
    pub armor_hit: Option<bool>,
    pub close_range: Option<bool>,
    pub suppressed: Option<bool>,
    pub reveal_chance: Option<f64>,
    pub counts_as: Option<CountsAs>,
    pub night_sight: Option<bool>,
    pub fires: Option<String>,
    pub fires_chance: Option<f64>,
    pub fires_ammo: Option<i64>,
    pub prone: Option<bool>,
    pub melee_damage: Option<Dice>,
    pub melee_skill: Option<f64>,
    pub melee_defense: Option<f64>,
    pub vehicle_damage: Option<BTreeMap<String, Dice>>,
    pub buff: Option<BuffRef>,
    /// What each shot costs: `{ <resource> = n }`, from the soldier's resources.
    pub cost: Option<BTreeMap<String, f64>>,
    pub ranged: Option<bool>,
    pub charge: Option<bool>,
    pub reload_time: Option<f64>,
    pub muzzle_smoke: Option<f64>,
    pub volley_stagger: Option<f64>,
    /// How far in pixels its shots are heard by soldiers who listen (`QM.AI`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise: Option<f64>,
    /// A line from the muzzle to where the shot ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam: Option<BeamDef>,
    /// Times what soldiers of his side close by take off the shooter's aim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obstruction: Option<f64>,
    /// How a soldier who holds it is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose: Option<WeaponPose>,
}

impl WeaponDef {
    /// The behaviour keys set on the weapon itself.
    pub fn own_behaviour(&self) -> WeaponBehaviour {
        WeaponBehaviour {
            ranged: self.ranged,
            charge: self.charge,
            reload_time: self.reload_time,
            muzzle_smoke: self.muzzle_smoke,
            volley_stagger: self.volley_stagger,
            noise: self.noise,
            beam: self.beam.clone(),
            obstruction: self.obstruction,
            pose: self.pose.clone(),
            ammo: self.ammo,
            when_empty: self.when_empty,
            casing: self.casing.clone(),
            pellets: self.pellets,
            tracer: self.tracer.clone(),
            miss_morale: self.miss_morale,
            breaks_trees: self.breaks_trees,
            heavy_hits: self.heavy_hits,
            vehicle_burst: self.vehicle_burst.clone(),
            gibs: self.gibs,
            armor_hit: self.armor_hit,
            close_range: self.close_range,
            suppressed: self.suppressed,
            reveal_chance: self.reveal_chance,
            counts_as: self.counts_as,
            night_sight: self.night_sight,
            fires: self.fires.clone(),
            fires_chance: self.fires_chance,
            fires_ammo: self.fires_ammo,
            prone: self.prone,
            melee_damage: self.melee_damage,
            melee_skill: self.melee_skill,
            melee_defense: self.melee_defense,
            vehicle_damage: self.vehicle_damage.clone(),
            buff: self.buff.clone(),
            cost: self.cost.clone(),
        }
    }
}

/// `[weapon_kinds.<id>]`: a reusable set of behaviour properties, starting from a game weapon's.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponKindDef {
    /// A game weapon whose behaviour the kind starts from.
    pub like: Option<String>,
    pub ammo: Option<AmmoMode>,
    pub when_empty: Option<WhenEmpty>,
    pub casing: Option<Look<Casing>>,
    pub pellets: Option<bool>,
    pub tracer: Option<Look<Tracer>>,
    pub miss_morale: Option<bool>,
    pub breaks_trees: Option<bool>,
    pub heavy_hits: Option<bool>,
    pub vehicle_burst: Option<String>,
    pub gibs: Option<bool>,
    pub armor_hit: Option<bool>,
    pub close_range: Option<bool>,
    pub suppressed: Option<bool>,
    pub reveal_chance: Option<f64>,
    pub counts_as: Option<CountsAs>,
    pub night_sight: Option<bool>,
    pub fires: Option<String>,
    pub fires_chance: Option<f64>,
    pub fires_ammo: Option<i64>,
    pub prone: Option<bool>,
    pub melee_damage: Option<Dice>,
    pub melee_skill: Option<f64>,
    pub melee_defense: Option<f64>,
    pub vehicle_damage: Option<BTreeMap<String, Dice>>,
    pub buff: Option<BuffRef>,
    /// What each shot costs: `{ <resource> = n }`, from the soldier's resources.
    pub cost: Option<BTreeMap<String, f64>>,
    pub ranged: Option<bool>,
    pub charge: Option<bool>,
    pub reload_time: Option<f64>,
    pub muzzle_smoke: Option<f64>,
    pub volley_stagger: Option<f64>,
    /// How far in pixels its shots are heard by soldiers who listen (`QM.AI`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise: Option<f64>,
    /// A line from the muzzle to where the shot ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam: Option<BeamDef>,
    /// Times what soldiers of his side close by take off the shooter's aim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obstruction: Option<f64>,
    /// How a soldier who holds it is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose: Option<WeaponPose>,
}

impl WeaponKindDef {
    /// The behaviour keys set on the kind itself.
    pub fn own_behaviour(&self) -> WeaponBehaviour {
        WeaponBehaviour {
            ranged: self.ranged,
            charge: self.charge,
            reload_time: self.reload_time,
            muzzle_smoke: self.muzzle_smoke,
            volley_stagger: self.volley_stagger,
            noise: self.noise,
            beam: self.beam.clone(),
            obstruction: self.obstruction,
            pose: self.pose.clone(),
            ammo: self.ammo,
            when_empty: self.when_empty,
            casing: self.casing.clone(),
            pellets: self.pellets,
            tracer: self.tracer.clone(),
            miss_morale: self.miss_morale,
            breaks_trees: self.breaks_trees,
            heavy_hits: self.heavy_hits,
            vehicle_burst: self.vehicle_burst.clone(),
            gibs: self.gibs,
            armor_hit: self.armor_hit,
            close_range: self.close_range,
            suppressed: self.suppressed,
            reveal_chance: self.reveal_chance,
            counts_as: self.counts_as,
            night_sight: self.night_sight,
            fires: self.fires.clone(),
            fires_chance: self.fires_chance,
            fires_ammo: self.fires_ammo,
            prone: self.prone,
            melee_damage: self.melee_damage,
            melee_skill: self.melee_skill,
            melee_defense: self.melee_defense,
            vehicle_damage: self.vehicle_damage.clone(),
            buff: self.buff.clone(),
            cost: self.cost.clone(),
        }
    }
}

/// Where a weapon's shots come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AmmoMode {
    /// The weapon's own magazine (`ammo`, `maxAmmo`), refilled by reloading.
    Magazine,
    /// The soldier's AT rifle shots (`atRifleShot`): the game's AT rifle picked up as loot.
    Charges,
}

impl AmmoMode {
    /// What goes with it when `when_empty` is not set: a magazine reloads, charges switch back.
    pub fn when_empty(self) -> WhenEmpty {
        match self {
            AmmoMode::Magazine => WhenEmpty::Reload,
            AmmoMode::Charges => WhenEmpty::SwitchBack,
        }
    }
}

/// What a soldier does when the weapon is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenEmpty {
    Reload,
    /// Back to the gun he had before he picked this one up.
    SwitchBack,
}

/// The casing a shot drops (the game: by class, a shotgun its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Casing {
    Shell,
    SmallShell,
    BigShell,
    ShotgunShell,
    None,
}

/// The tracer a missed shot leaves (rounds with special ammo keep theirs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Tracer {
    Normal,
    Red,
    ArmorPiercing,
    Incendiary,
    Heavy,
    None,
}

/// The weapon role the game's checks for SMGs and LMGs see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CountsAs {
    Smg,
    Lmg,
    Rifle,
}

/// A weapon's behaviour where the game decides by its class or tag. `None` keeps the game's.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct WeaponBehaviour {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ammo: Option<AmmoMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when_empty: Option<WhenEmpty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub casing: Option<Look<Casing>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pellets: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracer: Option<Look<Tracer>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub miss_morale: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breaks_trees: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heavy_hits: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle_burst: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gibs: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor_hit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_range: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppressed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal_chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts_as: Option<CountsAs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub night_sight: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires_chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires_ammo: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melee_damage: Option<Dice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melee_skill: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melee_defense: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle_damage: Option<BTreeMap<String, Dice>>,
    /// Held while the weapon is in hand. Resolved to a buff's id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff: Option<BuffRef>,
    /// Paid for each shot. Resolved to full resource ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<BTreeMap<String, f64>>,
    /// `false`: a hand-to-hand weapon. Its soldier never fires it and never aims it at a soldier; he fights within the
    /// game's hand-to-hand reach (30 pixels), and still throws grenades and uses launchers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranged: Option<bool>,
    /// With `ranged = false`: the soldier runs at the enemy he would have fired at, as the
    /// game's zombies do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge: Option<bool>,
    /// Seconds a reload takes (the game's: 5.7 for every gun).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload_time: Option<f64>,
    /// Seconds each shot's smoke hangs at the muzzle, blocking sight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muzzle_smoke: Option<f64>,
    /// Seconds a volley's shots are spread over (a volley ability fires every such weapon at once).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volley_stagger: Option<f64>,
    /// How far in pixels its shots are heard by soldiers who listen (`QM.AI`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise: Option<f64>,
    /// A line from the muzzle to where the shot ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam: Option<BeamDef>,
    /// Times what soldiers of his side close by take off the shooter's aim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obstruction: Option<f64>,
    /// How a soldier who holds it is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose: Option<WeaponPose>,
}

/// A weapon's `pose`: the soldier's own frames for it (`<name>_<state>` in his unit's art) and, by
/// the game's state (`vanilla::POSE_STATES`), how the weapon is held.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct WeaponPose {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub states: BTreeMap<String, WeaponHold>,
}

/// How a weapon is held in one state.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeaponHold {
    /// `top` (its image from above), `side` or `none`; the game's for the state unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// Degrees clockwise from straight ahead (0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    /// Pixels ahead of him, and to his right.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

/// The views a weapon's `pose` draws it in.
pub const POSE_VIEWS: &[&str] = &["top", "side", "none"];

/// `[standard_issue]`: what the Standardization battle condition leaves and hands out.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StandardIssueDef {
    /// Weapons anyone may keep.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    /// The weapon handed out to a class `classes` leaves out; the game's unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Class -> its weapon.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<String, String>,
}

/// A buff a weapon, skill or class names: a buff's name, or a table defining one right there.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum BuffRef {
    Name(String),
    Inline(Box<BuffDef>),
}

/// `[buffs.<name>]`: a soldier modifier, starting from a game buff (`like`), with any of the
/// game's buff numbers (`vanilla::BUFF_STATS`) and QuarterMaster's (`vanilla::QM_BUFF_STATS`).
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct BuffDef {
    pub like: Option<String>,
    /// Shown when it runs out ("<name> elapsed"); the buff's own name unless set.
    pub name: Option<String>,
    pub time: Option<BuffTime>,
    /// false: given again while it is on, it starts over instead of adding a second one.
    pub stack: Option<bool>,
    /// Whoever holds the buff gives it to the soldiers around him while they are in range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aura: Option<AuraDef>,
    /// Held by every soldier (or vehicle) that matches: a class, a unit, a rank, a side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_by: Option<HeldByDef>,
    /// Taken each second while it is on: `{ <resource> = n }`. Short, the buff comes off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drain: Option<BTreeMap<String, f64>>,
    #[serde(flatten)]
    pub stats: BTreeMap<String, toml::Value>,
}

/// `aura = { radius, targets, self }`: the buff reaches the soldiers within `radius` of its
/// holder while they are there.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AuraDef {
    /// In the game's units (the officer's Tactical skill reaches 200).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// "allies" (the default), "enemies", "squad" (the player's soldiers) or "all".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<String>,
    /// false: the holder gives it but goes without it himself (true unless set).
    #[serde(rename = "self", skip_serializing_if = "Option::is_none")]
    pub self_: Option<bool>,
    /// Each further holder in reach adds this share of the numbers (0 or more).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// The most holders counted (1 or more; 5 unless set when `scale` is).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

/// `held_by = { classes, units, ranks, vehicles, side }`: who holds the buff. A soldier holds it
/// when he matches every list given; `vehicles` makes vehicles of those tags hold it (they give
/// its aura); `side` alone means every soldier of that side.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HeldByDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranks: Option<Vec<RankRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// Map objects that hold it while they stand: a catalogue name (`"car"`), a map group
    /// member's id (`"<mod>:<id>"`) or a game image's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objects: Option<Vec<String>>,
    /// Trees that hold it: `true` for every tree, or their types (1 to 10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trees: Option<TreesRef>,
    /// Every object a map type's group placed (`"<mod id>:<map type>:<group>"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<String>>,
}

/// `held_by.trees`: every tree, or trees of these types.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum TreesRef {
    All(bool),
    Types(Vec<i64>),
}

/// A rank, 0 to 4 (4 in Classic, from 100 experience), or `"recruit"`: no rank yet (a Recruit or a Cadet).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum RankRef {
    Num(i64),
    Word(String),
}

/// Who an aura reaches, from its holder.
pub const AURA_TARGETS: &[&str] = &["allies", "enemies", "squad", "all", "objects"];

/// Seconds, or `"lasting"`: it never runs out.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum BuffTime {
    Seconds(f64),
    Word(String),
}

/// A checked buff, as `QM.Buffs.define` takes it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ResolvedBuff {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<BuffTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aura: Option<AuraDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_by: Option<HeldByDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drain: Option<BTreeMap<String, f64>>,
    #[serde(flatten)]
    pub stats: BTreeMap<String, f64>,
}

/// A buff's keys, checked: like is a game buff, time is seconds or "lasting", and every other
/// key one of the game's buff numbers. None when it has an error; the messages go in `diags`.
pub fn resolve_buff(
    label: &str,
    name: &str,
    def: &BuffDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedBuff> {
    let mut ok = true;
    if let Some(l) = &def.like {
        if !vanilla::GAME_BUFFS.contains(&l.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.like: \"{l}\" is not one of the game's buffs ({}).",
                vanilla::GAME_BUFFS.join(", ")
            )));
            ok = false;
        }
    }
    match &def.time {
        Some(BuffTime::Seconds(n)) if *n <= 0.0 => {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.time: seconds more than 0, or \"lasting\"."
            )));
            ok = false;
        }
        Some(BuffTime::Word(w)) if w != "lasting" => {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.time: \"{w}\" is not a time; seconds, or \"lasting\"."
            )));
            ok = false;
        }
        _ => {}
    }
    let mut stats = BTreeMap::new();
    for (k, v) in &def.stats {
        let own = vanilla::QM_BUFF_STATS
            .iter()
            .chain(vanilla::OBJECT_BUFF_STATS)
            .find(|(n, ..)| n == k);
        if !vanilla::BUFF_STATS.contains(&k.as_str()) && own.is_none() {
            let qm: Vec<&str> = vanilla::QM_BUFF_STATS
                .iter()
                .chain(vanilla::OBJECT_BUFF_STATS)
                .map(|(n, ..)| *n)
                .collect();
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.{k}: not a buff number; use like, name, time, stack, one of the game's ({}) or one of QuarterMaster's ({}).",
                vanilla::BUFF_STATS.join(", "),
                qm.join(", ")
            )));
            ok = false;
            continue;
        }
        match v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
            Some(n) => {
                if let Some((_, lo, hi, whole)) = own {
                    if n < *lo || n > *hi || (*whole && n.fract() != 0.0) {
                        let what = if *whole { "a whole number" } else { "a number" };
                        diags.push(ManifestDiagnostic::error(format!(
                            "{label}.{k} is {what} from {lo} to {hi}."
                        )));
                        ok = false;
                        continue;
                    }
                }
                stats.insert(k.clone(), n);
            }
            None => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.{k} is a number."
                )));
                ok = false;
            }
        }
    }
    if def.like.is_none() && stats.is_empty() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: sets no numbers; the buff does nothing but show its name."
        )));
    }
    if let Some(a) = &def.aura {
        ok &= check_aura(label, a, diags);
    }
    if let Some(h) = &def.held_by {
        ok &= check_held_by(label, h, def.aura.is_some(), diags);
    }
    ok &= amounts_ok(&format!("{label}.drain"), def.drain.as_ref(), diags);
    ok.then(|| ResolvedBuff {
        like: def.like.clone(),
        name: def.name.clone().unwrap_or_else(|| name.to_string()),
        time: def.time.clone(),
        stack: def.stack,
        aura: def.aura.clone(),
        held_by: def.held_by.clone(),
        drain: def.drain.clone(),
        stats,
    })
}

/// A buff's `aura`, checked: a radius above 0 and a known target.
fn check_aura(label: &str, a: &AuraDef, diags: &mut Vec<ManifestDiagnostic>) -> bool {
    let mut ok = true;
    match a.radius {
        Some(r) if r > 0.0 => {}
        Some(_) => {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.aura.radius is a distance more than 0 (the officer's Tactical skill reaches 200)."
            )));
            ok = false;
        }
        None => {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.aura needs a radius: how far it reaches, more than 0 (the officer's Tactical skill reaches 200)."
            )));
            ok = false;
        }
    }
    if let Some(t) = &a.targets {
        if !AURA_TARGETS.contains(&t.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.aura.targets: \"{t}\" is not one of {}.",
                AURA_TARGETS.join(", ")
            )));
            ok = false;
        }
    }
    if a.scale.is_some_and(|s| !s.is_finite() || s < 0.0) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.aura.scale: the share each further holder in reach adds, 0 or more."
        )));
        ok = false;
    }
    if a.max.is_some_and(|m| m < 1) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.aura.max: the most holders counted, 1 or more."
        )));
        ok = false;
    }
    ok
}

/// A buff's `held_by`, checked: units, ranks and the side the game knows; classes and
/// vehicles a warning when not the game's (a mod may add them), vehicles only with an aura.
fn check_held_by(
    label: &str,
    h: &HeldByDef,
    aura: bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let mut ok = true;
    let mut err = |diags: &mut Vec<ManifestDiagnostic>, msg: String| {
        diags.push(ManifestDiagnostic::error(msg));
        ok = false;
    };
    let empty = |l: &Option<Vec<_>>| l.as_ref().is_none_or(|v: &Vec<_>| v.is_empty());
    let no_trees = match &h.trees {
        None | Some(TreesRef::All(false)) => true,
        Some(TreesRef::Types(t)) => t.is_empty(),
        Some(TreesRef::All(true)) => false,
    };
    if empty(&h.classes)
        && empty(&h.units)
        && h.ranks.as_ref().is_none_or(|v| v.is_empty())
        && empty(&h.vehicles)
        && h.side.is_none()
        && empty(&h.objects)
        && empty(&h.groups)
        && no_trees
    {
        err(
            diags,
            format!(
                "{label}.held_by names no one: give classes, units, ranks, vehicles, objects, trees, groups or a side."
            ),
        );
    }
    if let Some(TreesRef::Types(t)) = &h.trees {
        for n in t {
            if !(1..=10).contains(n) {
                err(
                    diags,
                    format!("{label}.held_by.trees: {n} is not a tree type; 1 to 10, or true for every tree."),
                );
            }
        }
    }
    for o in h.objects.iter().flatten().chain(h.groups.iter().flatten()) {
        if o.trim().is_empty() {
            err(
                diags,
                format!("{label}.held_by: an empty object or group name."),
            );
        }
    }
    for c in h.classes.iter().flatten() {
        if !vanilla::is_spec(c) {
            let all: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.held_by.classes: \"{c}\" is not one of the game's classes ({}), so only a soldier a mod gives that class holds the buff.",
                all.join(", ")
            )));
        }
    }
    for u in h.units.iter().flatten() {
        if !vanilla::ALL_VARIANTS.contains(&u.as_str()) {
            err(
                diags,
                format!(
                    "{label}.held_by.units: \"{u}\" is not a unit ({}).",
                    vanilla::ALL_VARIANTS.join(", ")
                ),
            );
        }
    }
    for r in h.ranks.iter().flatten() {
        let good = match r {
            RankRef::Num(n) => (0..=4).contains(n),
            RankRef::Word(w) => w == "recruit",
        };
        if !good {
            let shown = match r {
                RankRef::Num(n) => n.to_string(),
                RankRef::Word(w) => format!("\"{w}\""),
            };
            err(
                diags,
                format!("{label}.held_by.ranks: {shown} is not a rank; 0 to 4, or \"recruit\" for no rank yet."),
            );
        }
    }
    if let Some(s) = &h.side {
        if s != "allied" && s != "axis" {
            err(
                diags,
                format!("{label}.held_by.side: \"{s}\" is not a side; \"allied\" or \"axis\"."),
            );
        }
    }
    if !empty(&h.vehicles) && !aura {
        err(
            diags,
            format!("{label}.held_by.vehicles: a vehicle wears no buffs; give the buff an aura for its vehicles to give."),
        );
    }
    for v in h.vehicles.iter().flatten() {
        if vanilla::vehicle_side(v).is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.held_by.vehicles: \"{v}\" is not one of the game's vehicles; it has to be one a mod adds."
            )));
        }
    }
    ok
}

/// `[perks.<id>]`: a new perk a promoted soldier can draw, or one of the game's (by its name)
/// changed or taken out.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerkDef {
    pub name: Option<String>,
    pub text: Option<String>,
    /// A faction: an image file. qm.toml: an image's name in the game.
    pub icon: Option<String>,
    /// Held while the soldier has the perk.
    pub buff: Option<BuffRef>,
    /// How often it comes up next to a game perk (1).
    pub weight: Option<f64>,
    /// Only soldiers of these classes draw it.
    pub classes: Option<Vec<String>>,
    /// A game perk: never drawn.
    #[serde(default)]
    pub remove: bool,
}

/// A perk, checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedPerk {
    /// A game perk's number (1 to 21); none for a new perk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The buff's full name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
}

/// A perk's keys apart from its icon and buff: a game perk by name, or a new perk with a name.
/// None when it has an error.
pub fn resolve_perk(
    label: &str,
    key: &str,
    def: &PerkDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedPerk> {
    let game = vanilla::game_perk(key);
    let mut ok = true;
    if game.is_none() {
        if !is_tag(key) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: a perk's id uses only letters, digits and underscores."
            )));
            ok = false;
        }
        if def.remove {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: remove is for one of the game's perks ({}); \"{key}\" is not one.",
                vanilla::GAME_PERKS.join(", ")
            )));
            ok = false;
        }
        if def.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: a new perk needs a name (or \"{key}\" is meant to be one of the game's perks: {}).",
                vanilla::GAME_PERKS.join(", ")
            )));
            ok = false;
        }
    }
    if let Some(w) = def.weight {
        if w < 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.weight: no less than 0 (a game perk's is 1)."
            )));
            ok = false;
        }
    }
    let mut classes = Vec::new();
    for c in def.classes.iter().flatten() {
        if vanilla::is_spec(c) {
            classes.push(c.clone());
        } else {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.classes: \"{c}\" is not a class slot."
            )));
            ok = false;
        }
    }
    if !ok {
        return None;
    }
    Some(ResolvedPerk {
        game,
        name: def.name.clone(),
        text: def.text.clone(),
        icon: None,
        buff: None,
        weight: def.weight,
        classes,
        remove: def.remove,
    })
}

/// `[conditions.<id>]`: a battle condition drawn for a Campaign battle, new or one of the game's
/// (by its name) changed: its title, text and image, how often it is drawn, and what it does
/// (a game condition's effects, buffs for a side, vehicle swaps, loot and call-ins).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionDef {
    pub title: Option<String>,
    pub text: Option<String>,
    /// A faction: an image file. qm.toml: an image's name in the game.
    pub icon: Option<String>,
    pub weight: Option<f64>,
    #[serde(default)]
    pub remove: bool,
    /// Game conditions whose effects it has too: names or numbers.
    pub like: Option<ConditionLike>,
    /// `allied`, `axis` or `both` -> a buff every soldier of that side holds.
    #[serde(default)]
    pub buffs: BTreeMap<String, BuffRef>,
    /// Vehicle tag -> what the game sends in its place while the condition holds.
    #[serde(default)]
    pub vehicle_swap: BTreeMap<String, VehicleSwap>,
    #[serde(default)]
    pub loot: Vec<ConditionLoot>,
    #[serde(default)]
    pub ordnance: Vec<ConditionOrdnance>,
    /// Game image -> the image shown in its place while the condition holds, as a `[sprites]`
    /// entry (a file, or a table with the file, a size and a place).
    #[serde(default)]
    pub sprites: BTreeMap<String, SpriteEntry>,
    /// Where in the Campaign it is drawn: steps, sectors (a weight or "always" there), not_in.
    pub r#where: Option<Where>,
    /// The game's battle-condition numbers (`vanilla::BC_MODS`), added while it holds.
    #[serde(default)]
    pub bc_mods: BTreeMap<String, f64>,
    /// 0 to 1: the battle drawn dark, 1 as the game's night.
    pub darkness: Option<f64>,
    /// Call-ins refused while it holds (`vanilla::CALL_IN_KINDS`): a list for the Allies', or
    /// `allied`, `axis` and `both` lists.
    pub blocks: Option<ConditionBlocks>,
    /// Objects put on the map as the battle starts.
    #[serde(default)]
    pub place: Vec<PlaceDef>,
    /// What the squad has to do in its battle, and the XP it pays.
    pub objective: Option<ObjectiveDef>,
    /// Conditions never drawn on the same card as this one: the game's by name, the same file's
    /// by key, another mod's as `<mod id>:<key>`.
    #[serde(default)]
    pub not_with: Vec<String>,
}

/// A condition's `blocks`: the Allies' call-ins, or each side's.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ConditionBlocks {
    Allied(Vec<String>),
    Sides(BTreeMap<String, Vec<String>>),
}

/// A condition's image while it holds: its file (relative to the mod folder until the faction
/// compile or the loader resolves it) and the size and place it is shown at.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedConditionSprite {
    pub file: String,
    #[serde(flatten)]
    pub rule: ResolvedSpriteSize,
}

/// One game condition, or several, by name or number.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ConditionLike {
    One(ConditionRef),
    Many(Vec<ConditionRef>),
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ConditionRef {
    Number(u32),
    Name(String),
}

/// Loot on the ground as the battle starts.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionLoot {
    pub item: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default = "start")]
    pub at: String,
}

/// Ordnance called in as the battle starts, or through the battle with `every`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionOrdnance {
    pub id: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default = "enemy")]
    pub at: String,
    /// Seconds between call-ins, or `[min, max]` for a random wait: it comes again and again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every: Option<Seconds>,
    /// Seconds before the first (the first wait of `every` unless set; 0: as the battle starts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<f64>,
    /// How many times it comes, at most (every battle long unless set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<u32>,
    /// Whose it is: "allied" (the player's side, the default) or "axis" (the enemy's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// Seconds: a number, or `[min, max]` for a random one between.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Seconds {
    Fixed(f64),
    Range([f64; 2]),
}

fn one() -> u32 {
    1
}
fn start() -> String {
    "start".into()
}
fn enemy() -> String {
    "enemy".into()
}

/// One `place` entry: objects put on the map (on a condition as its battle starts, by an
/// ability where it is used, by `qm.toml`'s `[map]` at every battle's start).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceDef {
    /// One of the game's map objects (`vanilla::GAME_OBJECTS`); `prop` when only an image is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    /// A new image for it: a file in the mod (a game image's name in `qm.toml` too).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The image it leaves when it is destroyed, as `image`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destroyed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// A place (`vanilla::PLACE_AT`) or `[x, y]` on the map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt>,
    /// How far from the place they are scattered (150 for more than one, else 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
    /// One under another, `gap` apart, instead of scattered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub line: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Its cover: a value, `false` for none, or a table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<PlaceCover>,
    /// A buff it gives those near it while it stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aura: Option<PlaceAura>,
    /// Its size, as the game's (10 is the image's own size).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// Whose it is, for its aura: "allied" (the default) or "axis".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// A `fire`: seconds it burns, or "lasting" (the default).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<BuffTime>,
    /// A `fire`: it spreads as the game's do.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spreads: bool,
    /// A map type's objects only: true puts them all on its roads, turned along them; false keeps
    /// them off. Unset, things a street has (vehicles, carts, crates, barrels, barricades, sandbags,
    /// rubble, props) stand on a road a third of the time; the rest keep off. They always keep
    /// off buildings and each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_roads: Option<bool>,
    /// `[map]` only: where in the Campaign it is put down.
    #[serde(skip_serializing)]
    pub r#where: Option<Where>,
}

/// A condition's `objective`: what the squad has to do in its battle, and the XP it pays (a
/// multiplier when it is met, another when it is not), as the game's own objective conditions.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveDef {
    /// `vanilla::OBJECTIVE_KINDS`.
    pub kind: String,
    /// A place, `[x, y]`, or a place entry: the object put down there is the marker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ObjectiveTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// The time it has, from the start of the battle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<f64>,
    /// hold: how long the spot is held, in all; clear: how long it stays clear.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// The battle's XP multiplied by this when it is met (2 unless set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<f64>,
    /// ... and by this when it is not (0 unless set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fail: Option<f64>,
    /// The line on screen as it begins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub met_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_text: Option<String>,
    /// carry: where the crate lies; escort: where the escort starts. `start` unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<PlaceAt>,
    /// escort: the soldier's unit (`base` unless set) ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// ... or a vehicle instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<String>,
    /// escort: the soldier's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// An objective's target: a place, `[x, y]`, or an object put down for it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ObjectiveTarget {
    Point([f64; 2]),
    Named(String),
    Object(Box<PlaceDef>),
}

/// Where a `place` entry's objects go.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum PlaceAt {
    Point([f64; 2]),
    Named(String),
}

/// A placed object's cover.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum PlaceCover {
    Off(bool),
    Value(f64),
    Shape(CoverShape),
}

/// Cover laid as the game lays it: `sides` (two boxes either side, covering from across the
/// map), `box` (one box, every way) or `round` (a circle).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoverShape {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
}

/// A placed object's aura: a buff held by the soldiers near it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceAura {
    pub buff: BuffRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// allies (the default), enemies or all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<String>,
}

/// Which table a `place` list is on: what `at` and `where` may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceOn {
    Condition,
    Ability,
    Map,
}

/// A `place` list, checked: objects from the catalogue, places, counts, cover and auras.
pub fn check_place(
    label: &str,
    list: &[PlaceDef],
    on: PlaceOn,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let mut ok = true;
    for (i, p) in list.iter().enumerate() {
        if !check_place_entry(&format!("{label}.place[{i}]"), p, on, diags) {
            ok = false;
        }
        if p.on_roads.is_some() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.place[{i}].on_roads: only a map type's objects are put on its roads; this one goes where at says."
            )));
        }
    }
    ok
}

/// One place entry, checked; `at` names it in the messages.
pub fn check_place_entry(
    at: &str,
    p: &PlaceDef,
    on: PlaceOn,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let mut ok = true;
    let err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
    };
    let object = match (&p.object, &p.image) {
        (Some(o), _) => match vanilla::game_object(o) {
            Some(g) => Some(g),
            None => {
                err(
                    diags,
                    format!(
                        "{at}.object: \"{o}\" is not one of the game's map objects ({}).",
                        vanilla::GAME_OBJECTS
                            .iter()
                            .map(|g| g.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
                ok = false;
                None
            }
        },
        (None, Some(_)) => vanilla::game_object("prop"),
        (None, None) => {
            err(
                diags,
                format!("{at}: give an object (one of the game's map objects) or an image."),
            );
            ok = false;
            None
        }
    };
    if let Some(g) = object {
        if p.image.is_some() && g.list == "buildings" {
            err(diags, format!(
                "{at}.image: a building is drawn as its floor and roof; change those with [sprites] instead."
            ));
            ok = false;
        }
        if p.destroyed.is_some() && g.list != "placeables" {
            err(diags, format!(
                "{at}.destroyed: only a standing object leaves an image of the mod's when it is destroyed; a {} ({}) is not one.",
                g.name, g.list
            ));
            ok = false;
        }
        if g.name == "fire" {
            if p.image.is_some() || p.cover.is_some() || p.rotation.is_some() {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}: a fire has no image, cover or rotation to set; left out."
                )));
            }
        } else if p.time.is_some() || p.spreads {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: time and spreads are a fire's; left out."
            )));
        }
        if p.cover.is_some() && g.build.is_some() && !g.cover {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}.cover: the game's {} gives no cover to change; it is left out.",
                g.name
            )));
        } else if p.cover.is_some() && vanilla::OWN_COVER.contains(&g.name) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}.cover: a {} keeps the cover the game gives it; cover is left out.",
                g.name
            )));
        }
    }
    for (k, v) in [("image", &p.image), ("destroyed", &p.destroyed)] {
        if let Some(v) = v {
            if v.trim().is_empty() {
                err(diags, format!("{at}.{k}: empty."));
                ok = false;
            }
        }
    }
    if p.count == Some(0) {
        err(diags, format!("{at}.count: at least 1."));
        ok = false;
    } else if p.count.is_some_and(|c| c > 200) {
        diags.push(ManifestDiagnostic::warning(format!(
            "{at}.count: {} objects is a lot for one battle.",
            p.count.unwrap_or(0)
        )));
    }
    match &p.at {
        Some(PlaceAt::Named(n)) => {
            let allowed: Vec<&str> = vanilla::PLACE_AT
                .iter()
                .copied()
                .filter(|a| *a != "click" || on == PlaceOn::Ability)
                .collect();
            if !allowed.contains(&n.as_str()) {
                err(
                    diags,
                    format!("{at}.at: one of {}, or [x, y].", allowed.join(", ")),
                );
                ok = false;
            }
        }
        Some(PlaceAt::Point([x, y])) if !x.is_finite() || !y.is_finite() => {
            err(diags, format!("{at}.at: [x, y], two numbers."));
            ok = false;
        }
        _ => {}
    }
    for (k, v) in [("spread", p.spread), ("size", p.size)] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            err(diags, format!("{at}.{k}: a number, 0 or more."));
            ok = false;
        }
    }
    if p.size == Some(0.0) {
        err(diags, format!("{at}.size: more than 0."));
        ok = false;
    }
    if p.gap.is_some_and(|v| !v.is_finite() || v <= 0.0) {
        err(diags, format!("{at}.gap: more than 0."));
        ok = false;
    }
    if p.gap.is_some() && !p.line {
        diags.push(ManifestDiagnostic::warning(format!(
            "{at}.gap: is for line = true; scattered objects use spread."
        )));
    }
    if p.line && p.spread.is_some() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{at}.spread: a line is laid one under another; spread is left out."
        )));
    }
    match &p.cover {
        Some(PlaceCover::Off(true)) => {
            err(
                diags,
                format!("{at}.cover: false for none, or its value (0 to 100), or a table."),
            );
            ok = false;
        }
        Some(PlaceCover::Value(v)) if !(0.0..=100.0).contains(v) => {
            err(diags, format!("{at}.cover: a value from 0 to 100."));
            ok = false;
        }
        Some(PlaceCover::Shape(s)) => {
            let shape =
                s.shape
                    .as_deref()
                    .unwrap_or(if s.radius.is_some() { "round" } else { "sides" });
            if !["sides", "box", "round"].contains(&shape) {
                err(diags, format!("{at}.cover.shape: sides, box or round."));
                ok = false;
            }
            if s.value.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
                err(diags, format!("{at}.cover.value: 0 to 100."));
                ok = false;
            }
            for (k, v) in [
                ("width", s.width),
                ("length", s.length),
                ("radius", s.radius),
                ("gap", s.gap),
            ] {
                if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
                    err(diags, format!("{at}.cover.{k}: a number, 0 or more."));
                    ok = false;
                }
            }
            if shape == "round" && (s.width.is_some() || s.length.is_some() || s.gap.is_some()) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.cover: round cover has a radius; width, length and gap are left out."
                )));
            }
            if shape != "round" && s.radius.is_some() {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.cover: radius is for round cover; it is left out."
                )));
            }
        }
        _ => {}
    }
    if let Some(a) = &p.aura {
        if a.radius.is_some_and(|r| !r.is_finite() || r <= 0.0) {
            err(diags, format!("{at}.aura.radius: more than 0."));
            ok = false;
        }
        if let Some(t) = &a.targets {
            if !["allies", "enemies", "all"].contains(&t.as_str()) {
                err(diags, format!("{at}.aura.targets: allies, enemies or all."));
                ok = false;
            }
        }
    }
    if let Some(s) = &p.side {
        if s != "allied" && s != "axis" {
            err(diags, format!("{at}.side: allied or axis."));
            ok = false;
        }
    }
    if p.r#where.is_some() && on != PlaceOn::Map {
        err(
            diags,
            format!(
            "{at}.where: is for [map] place; a condition's or an ability's objects come with it."
        ),
        );
        ok = false;
    }
    ok
}

/// A condition's `objective`, checked: its kind, and the keys that kind needs and takes.
pub fn check_objective(label: &str, o: &ObjectiveDef, diags: &mut Vec<ManifestDiagnostic>) -> bool {
    let at = format!("{label}.objective");
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let kind = o.kind.as_str();
    if !vanilla::OBJECTIVE_KINDS.contains(&kind) {
        diags.push(ManifestDiagnostic::error(format!(
            "{at}.kind: one of {}.",
            vanilla::OBJECTIVE_KINDS.join(", ")
        )));
        return false;
    }
    let places = vanilla::OBJECTIVE_AT;
    let check_at = |k: &str, a: &PlaceAt, errors: &mut Vec<String>| match a {
        PlaceAt::Named(n) if !places.contains(&n.as_str()) => errors.push(format!(
            "{at}.{k}: one of {}, or [x, y].",
            places.join(", ")
        )),
        PlaceAt::Point([x, y]) if !x.is_finite() || !y.is_finite() => {
            errors.push(format!("{at}.{k}: [x, y], two numbers."))
        }
        _ => {}
    };
    // The target.
    let needs_target = matches!(kind, "reach" | "hold" | "destroy" | "escort" | "clear");
    match &o.target {
        None if needs_target => errors.push(format!(
            "{at}.target: {kind} needs a target: a place, [x, y], or an object put down there ({{ object, at }})."
        )),
        Some(_) if kind == "timer" => warnings.push(format!(
            "{at}.target: a timer is the battle won in time; the target is left out."
        )),
        Some(ObjectiveTarget::Named(n)) => {
            check_at("target", &PlaceAt::Named(n.clone()), &mut errors)
        }
        Some(ObjectiveTarget::Point(p)) => check_at("target", &PlaceAt::Point(*p), &mut errors),
        Some(ObjectiveTarget::Object(p)) => {
            let mut d = Vec::new();
            if !check_place_entry(&format!("{at}.target"), p, PlaceOn::Condition, &mut d) {
                errors.push(String::new());
            }
            diags.extend(d);
            if p.count.is_some_and(|c| c != 1) {
                errors.push(format!("{at}.target.count: a target is one object."));
            }
            if p.line || p.gap.is_some() || p.spread.is_some() {
                warnings.push(format!(
                    "{at}.target: one object; line, gap and spread are left out."
                ));
            }
            if let Some(PlaceAt::Named(n)) = &p.at {
                if !places.contains(&n.as_str()) {
                    errors.push(format!(
                        "{at}.target.at: one of {}, or [x, y].",
                        places.join(", ")
                    ));
                }
            }
        }
        None => {}
    }
    if kind == "destroy" {
        match &o.target {
            Some(ObjectiveTarget::Object(p)) => {
                let g = p
                    .object
                    .as_deref()
                    .map(vanilla::game_object)
                    .unwrap_or_else(|| vanilla::game_object("prop"));
                if let Some(g) = g {
                    if g.list != "placeables" && g.list != "buildings" {
                        errors.push(format!(
                            "{at}.target.object: a {} ({}) is no target to destroy; destroy needs a standing object or a building.",
                            g.name, g.list
                        ));
                    }
                }
            }
            Some(_) => errors.push(format!(
                "{at}.target: destroy needs an object to destroy ({{ object, at }}), not a place."
            )),
            None => {}
        }
    }
    // Times.
    match kind {
        "timer" if o.minutes.is_none() => errors.push(format!(
            "{at}.minutes: a timer needs the minutes the battle has to be won in."
        )),
        "hold" | "clear" if o.seconds.is_none() => errors.push(format!(
            "{at}.seconds: {kind} needs the seconds the spot is {}.",
            if kind == "hold" {
                "held, in all"
            } else {
                "kept clear"
            }
        )),
        "hold" | "clear" => {}
        _ if o.seconds.is_some() => warnings.push(format!(
            "{at}.seconds: is for hold and clear; it is left out."
        )),
        _ => {}
    }
    for (k, v) in [
        ("minutes", o.minutes),
        ("seconds", o.seconds),
        ("radius", o.radius),
    ] {
        if v.is_some_and(|v| !v.is_finite() || v <= 0.0) {
            errors.push(format!("{at}.{k}: more than 0."));
        }
    }
    for (k, v) in [("reward", o.reward), ("fail", o.fail)] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            errors.push(format!(
                "{at}.{k}: the battle's XP is multiplied by it: 0 or more."
            ));
        }
    }
    // Where the crate or the escort starts.
    if let Some(f) = &o.from {
        if kind == "carry" || kind == "escort" {
            check_at("from", f, &mut errors);
        } else {
            warnings.push(format!(
                "{at}.from: is where carry's crate lies or escort's escort starts; it is left out."
            ));
        }
    }
    // The escort.
    if kind == "escort" {
        if o.unit.is_some() && o.vehicle.is_some() {
            errors.push(format!(
                "{at}: an escort is a soldier (unit) or a vehicle, not both."
            ));
        }
        if let Some(u) = &o.unit {
            if vanilla::spawn_tag(Side::Allied, u).is_none() {
                errors.push(format!(
                    "{at}.unit: \"{u}\" is not one of the player's side's units ({}).",
                    vanilla::spawn_units(Side::Allied).join(", ")
                ));
            }
        }
        if let Some(t) = &o.vehicle {
            if vanilla::vehicle_spawn(t).is_none() {
                errors.push(format!(
                    "{at}.vehicle: \"{t}\" is not a vehicle the game spawns."
                ));
            } else if vanilla::vehicle_side(t) != Some(Side::Allied) {
                errors.push(format!(
                    "{at}.vehicle: \"{t}\" is an Axis vehicle; the squad escorts its own side's."
                ));
            }
        }
        if o.name.is_some() && o.vehicle.is_some() {
            warnings.push(format!(
                "{at}.name: is the escorted soldier's; a vehicle keeps its own."
            ));
        }
    } else {
        for (k, v) in [
            ("unit", o.unit.is_some()),
            ("vehicle", o.vehicle.is_some()),
            ("name", o.name.is_some()),
        ] {
            if v {
                warnings.push(format!("{at}.{k}: is for escort; it is left out."));
            }
        }
    }
    for (k, v) in [
        ("text", &o.text),
        ("met_text", &o.met_text),
        ("failed_text", &o.failed_text),
    ] {
        if v.as_deref().is_some_and(|t| t.trim().is_empty()) {
            errors.push(format!("{at}.{k}: empty; leave it out for none."));
        }
    }
    let ok = errors.is_empty();
    diags.extend(
        errors
            .into_iter()
            .filter(|e| !e.is_empty())
            .map(ManifestDiagnostic::error),
    );
    diags.extend(warnings.into_iter().map(ManifestDiagnostic::warning));
    ok
}

/// A `qm.toml` place list's auras written in place, checked as buffs (a faction's are checked
/// as it names them).
fn check_place_buffs(label: &str, list: &[PlaceDef], diags: &mut Vec<ManifestDiagnostic>) {
    for (i, p) in list.iter().enumerate() {
        if let Some(PlaceAura {
            buff: BuffRef::Inline(b),
            ..
        }) = &p.aura
        {
            let _ = resolve_buff(&format!("{label}.place[{i}].aura.buff"), "aura", b, diags);
        }
    }
}

/// A battle condition, checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedCondition {
    /// A game condition's number (1 to 74); none for a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
    /// Game condition numbers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub like: Vec<u32>,
    /// Side -> the buff's full name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub buffs: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vehicle_swap: BTreeMap<String, BTreeMap<String, u32>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loot: Vec<ConditionLoot>,
    /// With full ordnance ids.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ordnance: Vec<ConditionOrdnance>,
    /// Game image -> the condition's image while it holds.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sprites: BTreeMap<String, ResolvedConditionSprite>,
    /// Where in the Campaign it is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<ResolvedWhere>,
    /// Name (as `vanilla::BC_MODS`) -> the number added.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bc_mods: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub darkness: Option<f64>,
    /// Side (`allied`, `axis`) -> the call-ins refused.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, Vec<String>>,
    /// Objects put on the map as the battle starts (image files resolved by the faction).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<PlaceDef>,
    /// What the squad has to do in its battle (a target object's images resolved by the faction).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective: Option<ObjectiveDef>,
    /// Conditions never drawn with it: the game's by name, the rest by full id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_with: Vec<String>,
}

/// Images shown while something holds (a condition, a Campaign map): game global -> a file and
/// the size and place `[sprites]` takes. None, with errors, when one is wrong.
pub fn resolve_held_sprites(
    label: &str,
    what: &str,
    sprites: &BTreeMap<String, SpriteEntry>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<BTreeMap<String, ResolvedConditionSprite>> {
    let mut ok = true;
    let mut out = BTreeMap::new();
    for (global, entry) in sprites {
        let at = format!("{label}.sprites.{global}");
        if !is_identifier(global) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: \"{global}\" is not a valid game global name."
            )));
            ok = false;
            continue;
        }
        let Some(file) = entry.file() else {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: needs a file, the image shown while {what} holds."
            )));
            ok = false;
            continue;
        };
        if matches!(entry, SpriteEntry::Table(t) if t.new) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: new is for [sprites]; an image shown while {what} holds stands in for one of the game's."
            )));
        } else if !vanilla::is_image(global) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: {}, so nothing would show this one.",
                vanilla::no_such_image(global)
            )));
        } else if let Some(note) = vanilla::undrawn_turret_note(global) {
            diags.push(ManifestDiagnostic::warning(format!("{at}: {note}")));
        }
        let rule = match entry {
            SpriteEntry::File(_) => Some(ResolvedSpriteSize::default()),
            SpriteEntry::Table(t) => {
                check_sprite_table(&at, global, t, true, diags).map(|r| r.unwrap_or_default())
            }
        };
        match rule {
            Some(rule) => {
                out.insert(
                    global.clone(),
                    ResolvedConditionSprite {
                        file: file.to_string(),
                        rule,
                    },
                );
            }
            None => ok = false,
        }
    }
    ok.then_some(out)
}

/// A condition's keys apart from its icon, buffs and ordnance ids. None when it has an error.
pub fn resolve_condition(
    label: &str,
    key: &str,
    def: &ConditionDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedCondition> {
    let game = vanilla::game_condition(key);
    let mut ok = true;
    if game.is_none() {
        if !is_tag(key) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: a condition's id uses only letters, digits and underscores."
            )));
            ok = false;
        }
        if def.remove {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: remove is for one of the game's conditions; \"{key}\" is not one (the wiki lists their names)."
            )));
            ok = false;
        }
        if def.title.as_deref().is_none_or(|n| n.trim().is_empty()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: a new condition needs a title (or \"{key}\" is meant to be one of the game's; the wiki lists their names)."
            )));
            ok = false;
        }
    }
    if def.weight.is_some_and(|w| w < 0.0) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.weight: no less than 0 (a game condition's is 1)."
        )));
        ok = false;
    }
    let mut like = Vec::new();
    let refs: Vec<&ConditionRef> = match &def.like {
        None => Vec::new(),
        Some(ConditionLike::One(r)) => vec![r],
        Some(ConditionLike::Many(v)) => v.iter().collect(),
    };
    for r in refs {
        let n = match r {
            ConditionRef::Number(n) if (1..=74).contains(n) => Some(*n),
            ConditionRef::Name(s) => vanilla::game_condition(s),
            _ => None,
        };
        match n {
            Some(n) => like.push(n),
            None => {
                let shown = match r {
                    ConditionRef::Number(n) => n.to_string(),
                    ConditionRef::Name(s) => format!("\"{s}\""),
                };
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.like: {shown} is not one of the game's conditions (a name, or 1 to 74)."
                )));
                ok = false;
            }
        }
    }
    if game.is_some() && def.like.is_some() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}.like does nothing on one of the game's conditions: make a new condition, with a title and this like."
        )));
    }
    for side in def.buffs.keys() {
        if !["allied", "axis", "both"].contains(&side.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.buffs.{side}: allied, axis or both."
            )));
            ok = false;
        }
    }
    let mut vehicle_swap = BTreeMap::new();
    for (tag, sw) in &def.vehicle_swap {
        let mut d = Vec::new();
        let t = resolve_vehicle_tweak(
            &format!("{label}.vehicle_swap.{tag}"),
            tag,
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            None,
            None,
            Some(sw),
            None,
            &mut d,
        );
        if d.iter().any(|x| x.severity == DiagnosticSeverity::Error) {
            ok = false;
        }
        diags.extend(d);
        if !t.swap.is_empty() {
            vehicle_swap.insert(tag.clone(), t.swap);
        }
    }
    for (i, l) in def.loot.iter().enumerate() {
        if !vanilla::is_game_item(&l.item) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.loot[{i}]: \"{}\" is not one of the game's loot names; it has to be one a mod adds.",
                l.item
            )));
        }
        if !vanilla::CONDITION_PLACES.contains(&l.at.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.loot[{i}].at: one of {}.",
                vanilla::CONDITION_PLACES.join(", ")
            )));
            ok = false;
        }
    }
    for (i, o) in def.ordnance.iter().enumerate() {
        let at = format!("{label}.ordnance[{i}]");
        if !vanilla::CONDITION_PLACES.contains(&o.at.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.at: one of {}.",
                vanilla::CONDITION_PLACES.join(", ")
            )));
            ok = false;
        }
        match o.every {
            Some(Seconds::Fixed(s)) if !s.is_finite() || s < 5.0 => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.every: 5 seconds or more between call-ins."
                )));
                ok = false;
            }
            Some(Seconds::Range([a, b]))
                if !a.is_finite() || !b.is_finite() || a < 5.0 || b < a =>
            {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.every: [min, max] with 5 <= min <= max seconds."
                )));
                ok = false;
            }
            _ => {}
        }
        if o.first.is_some_and(|f| !f.is_finite() || f < 0.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.first: seconds, 0 or more."
            )));
            ok = false;
        }
        if o.times == Some(0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.times: at least 1 (leave the entry out for none)."
            )));
            ok = false;
        }
        if o.every.is_none() && (o.times.is_some() || o.first.is_some()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: first and times go with every; without it the ordnance comes once, as the battle starts."
            )));
        }
        if o.by
            .as_deref()
            .is_some_and(|b| b != "allied" && b != "axis")
        {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.by: \"allied\" (the player's side) or \"axis\" (the enemy's)."
            )));
            ok = false;
        }
    }
    // Where in the Campaign it is drawn.
    let r#where = match &def.r#where {
        Some(w) => match campaign::resolve_where(&format!("{label}.where"), w, diags) {
            Some(w) => Some(w),
            None => {
                ok = false;
                None
            }
        },
        None => None,
    };
    let bc_mods = check_bc_mods(label, &def.bc_mods, diags, &mut ok);
    if def.darkness.is_some_and(|d| !(0.0..=1.0).contains(&d)) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.darkness is from 0 (day) to 1 (as dark as the game's night)."
        )));
        ok = false;
    }
    let blocks = check_blocks(label, def.blocks.as_ref(), diags, &mut ok);
    if !check_place(label, &def.place, PlaceOn::Condition, diags) {
        ok = false;
    }
    if let Some(o) = &def.objective {
        if !check_objective(label, o, diags) {
            ok = false;
        }
    }
    // Images shown while it holds: a file each, and the size and place [sprites] takes.
    let sprites = match resolve_held_sprites(label, "the condition", &def.sprites, diags) {
        Some(s) => s,
        None => {
            ok = false;
            BTreeMap::new()
        }
    };
    if !ok {
        return None;
    }
    Some(ResolvedCondition {
        game,
        title: def.title.clone(),
        text: def.text.clone(),
        icon: None,
        weight: def.weight,
        remove: def.remove,
        like,
        buffs: BTreeMap::new(),
        vehicle_swap,
        loot: def.loot.clone(),
        ordnance: def.ordnance.clone(),
        sprites,
        r#where,
        bc_mods,
        darkness: def.darkness,
        blocks,
        place: def.place.clone(),
        objective: def.objective.clone(),
        not_with: def.not_with.clone(),
    })
}

/// A condition's `bc_mods`, checked: names from `vanilla::BC_MODS`, a flag 0 or 1.
fn check_bc_mods(
    label: &str,
    mods: &BTreeMap<String, f64>,
    diags: &mut Vec<ManifestDiagnostic>,
    ok: &mut bool,
) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for (name, v) in mods {
        let at = format!("{label}.bc_mods.{name}");
        if let Some((_, _, why)) = vanilla::BC_MODS_UNUSED.iter().find(|(n, ..)| n == name) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: a condition cannot use it; {why}."
            )));
            *ok = false;
            continue;
        }
        let Some((_, _, flag, _)) = vanilla::BC_MODS.iter().find(|(n, ..)| n == name) else {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: not one of the game's battle-condition numbers (the wiki lists them)."
            )));
            *ok = false;
            continue;
        };
        if !v.is_finite() || (*flag && *v != 0.0 && *v != 1.0) {
            let what = if *flag { "1 (on) or 0" } else { "a number" };
            diags.push(ManifestDiagnostic::error(format!("{at} is {what}.")));
            *ok = false;
            continue;
        }
        out.insert(name.clone(), *v);
    }
    out
}

/// A condition's `blocks`, checked: a list is the Allies'; sides are allied, axis or both
/// (both goes to each); kinds from `vanilla::CALL_IN_KINDS`.
fn check_blocks(
    label: &str,
    blocks: Option<&ConditionBlocks>,
    diags: &mut Vec<ManifestDiagnostic>,
    ok: &mut bool,
) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let lists: Vec<(String, &Vec<String>)> = match blocks {
        None => Vec::new(),
        Some(ConditionBlocks::Allied(l)) => vec![("allied".to_string(), l)],
        Some(ConditionBlocks::Sides(m)) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
    };
    for (side, list) in lists {
        let sides: &[&str] = match side.as_str() {
            "allied" => &["allied"],
            "axis" => &["axis"],
            "both" => &["allied", "axis"],
            _ => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.blocks.{side}: allied, axis or both."
                )));
                *ok = false;
                continue;
            }
        };
        for kind in list {
            if !vanilla::CALL_IN_KINDS.contains(&kind.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.blocks: \"{kind}\" is not a call-in; one of {}.",
                    vanilla::CALL_IN_KINDS.join(", ")
                )));
                *ok = false;
                continue;
            }
            if kind == "supply" && side == "axis" {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{label}.blocks.axis: the Germans call in no supply drops; \"supply\" refuses nothing there."
                )));
            }
            for s in sides {
                let l = out.entry(s.to_string()).or_default();
                if !l.contains(kind) {
                    l.push(kind.clone());
                }
            }
        }
    }
    out
}

/// `[conditions]` in a mod's `qm.toml`, checked. Buffs written in place are checked as buffs.
/// `qm.toml`'s `[[waves]]`, checked as a faction's.
/// `weapons`: the tags of the mod's own.
pub fn check_waves(list: &[WaveDef], weapons: &BTreeSet<String>) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    waves::resolve_waves("waves", list, Some(weapons), &mut diags);
    waves::check_wave_places(list, &mut diags);
    diags
}

/// `qm.toml`'s `[[civilians]]`, checked as a faction's; `root` is the mod folder.
pub fn check_civilians(list: &[CiviliansDef], root: &Path) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    let exists = |rel: &str| root.join(rel).is_file();
    civilians::resolve_civilians("civilians", list, &exists, &mut diags);
    diags
}

/// `qm.toml`'s `[campaign]`, checked as a faction's (its image files are checked by the caller);
/// `types` are the keys of the file's `[map_types]`.
pub fn check_campaign(def: &CampaignDef, types: &[String]) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    campaign::resolve_campaign("[campaign]", def, Some(types), &[], &mut diags);
    diags
}

pub fn check_conditions(conditions: &BTreeMap<String, ConditionDef>) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    let mut wheres = Vec::new();
    for (key, def) in conditions {
        let label = format!("conditions.{key}");
        for name in &def.not_with {
            if let Some(d) = not_with_name(&label, name, conditions) {
                diags.push(d);
            }
        }
        if let Some(w) = resolve_condition(&label, key, def, &mut diags).and_then(|r| r.r#where) {
            wheres.push((key.clone(), w));
        }
        for (side, b) in &def.buffs {
            if let BuffRef::Inline(b) = b {
                let _ = resolve_buff(&format!("{label}.buffs.{side}"), key, b, &mut diags);
            }
        }
        check_place_buffs(&label, &def.place, &mut diags);
    }
    diags.extend(campaign::check_always(
        "conditions",
        wheres.iter().map(|(k, w)| (k.as_str(), w)),
    ));
    diags
}

/// `qm.toml`'s `[map]`: objects put on the map at the start of every battle (`place`, each
/// entry with a `where` block of its own if it should be only in some of the Campaign).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QmMapDef {
    #[serde(default)]
    pub place: Vec<PlaceDef>,
    /// Classic's maps: map types drawn by weight in place of the game's field.
    #[serde(default)]
    pub types: Vec<maps::MapTypePick>,
}

pub fn check_map(def: &QmMapDef, types: &[String]) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    maps::check_map_picks("map", &def.types, types, &mut diags);
    check_place("map", &def.place, PlaceOn::Map, &mut diags);
    check_place_buffs("map", &def.place, &mut diags);
    for (i, p) in def.place.iter().enumerate() {
        if let Some(w) = &p.r#where {
            let _ = campaign::resolve_where(&format!("map.place[{i}].where"), w, &mut diags);
        }
    }
    diags
}

/// `[abilities.<id>]`: a commander ability the player can be offered, new or one of the game's
/// (by its name) changed: what it does (an ordnance call-in, a vehicle, a squad buff), its
/// text, icon, cooldown, weight in the offer, and how it grows with rarity.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityDef {
    pub name: Option<String>,
    pub text: Option<String>,
    /// A faction: an image file. qm.toml: an image's name in the game.
    pub icon: Option<String>,
    pub weight: Option<f64>,
    #[serde(default)]
    pub remove: bool,
    /// Seconds of battle between uses (1800). On a game ability: the game's own unless set.
    pub cooldown: Option<f64>,
    /// An ordnance of kind artillery, airstrike, drop or loiter (a drone), called in on a clicked
    /// spot, or a guided round fired in at it from the side's edge of the screen.
    pub ordnance: Option<String>,
    /// A vehicle sent in, for `minutes`.
    pub vehicle: Option<String>,
    pub minutes: Option<f64>,
    /// A buff every soldier of the squad gets, for `time` seconds (the buff's own unless set).
    pub buff: Option<BuffRef>,
    pub time: Option<f64>,
    /// A game sound played when it is used (buffSound unless set).
    pub sound: Option<String>,
    /// Shown when it is used.
    pub announce: Option<String>,
    /// shots, minutes, cooldown, time, reveal, heal: added for each rarity tier above the first.
    #[serde(default)]
    pub per_rarity: BTreeMap<String, f64>,
    /// Seconds every enemy soldier and vehicle is marked, as the spotter plane does.
    pub reveal: Option<f64>,
    /// The player's soldiers healed around a spot.
    pub heal: Option<HealDef>,
    /// Soldiers sent in, led by the AI.
    pub reinforce: Option<ReinforceDef>,
    /// How many times it can be used in a battle.
    pub uses: Option<i64>,
    /// Objects put on the map: at the clicked spot (at = "click", the default) or a place.
    #[serde(default)]
    pub place: Vec<PlaceDef>,
    /// What using it costs: `{ <resource> = n }`, from the commander's resources.
    pub cost: Option<BTreeMap<String, f64>>,
    /// Every soldier of the player's with a volley weapon fires at once.
    pub volley: Option<VolleyDef>,
}

/// An ability's `volley`: `true` (every weapon with `volley_stagger`), or the weapons by tag,
/// and the seconds the shots spread over where a weapon has no `volley_stagger`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum VolleyDef {
    On(bool),
    Of {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        weapons: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stagger: Option<f64>,
    },
}

/// An ability's `heal`: how much, how far and where.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HealDef {
    /// "full" (the default) or health points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<HealAmount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// click (the default), all, or a place: start, front, squad, line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// A heal's amount: `"full"` or a number.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum HealAmount {
    Points(f64),
    Word(String),
}

/// An ability's `reinforce`: the soldiers and where they come.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReinforceDef {
    #[serde(default)]
    pub soldiers: Vec<ReinforcementDef>,
    /// start (the default), front, squad, line or click.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// Soldiers of one unit and class.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReinforcementDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
}

/// Where an ability heals, and where its reinforcements come.
pub const HEAL_PLACES: &[&str] = &["click", "all", "start", "front", "squad", "line"];
pub const REINFORCE_PLACES: &[&str] = &["start", "front", "squad", "line", "click"];
/// The most soldiers one ability sends in.
pub const MOST_REINFORCEMENTS: i64 = 40;

/// An ability, checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedAbility {
    /// A game ability's number (1 to 35); none for a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<f64>,
    /// The ordnance's full id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordnance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<f64>,
    /// The buff's full name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub per_rarity: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heal: Option<HealDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reinforce: Option<ReinforceDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uses: Option<i64>,
    /// Objects put on the map (image files resolved by the faction).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<PlaceDef>,
    /// Resource -> amount, from the commander's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<BTreeMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volley: Option<VolleyDef>,
}

/// An ability's keys apart from its icon, ordnance and buff names: a game ability by name, or
/// a new one with a name. None when it has an error.
pub fn resolve_ability(
    label: &str,
    key: &str,
    def: &AbilityDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedAbility> {
    let game = vanilla::game_ability(key);
    let mut ok = true;
    let effects = [
        def.ordnance.is_some(),
        def.vehicle.is_some(),
        def.buff.is_some(),
        def.reveal.is_some(),
        def.heal.is_some(),
        def.reinforce.is_some(),
        !def.place.is_empty(),
        matches!(
            &def.volley,
            Some(VolleyDef::On(true)) | Some(VolleyDef::Of { .. })
        ),
    ]
    .iter()
    .filter(|e| **e)
    .count();
    if let Some(VolleyDef::Of { stagger, weapons }) = &def.volley {
        if stagger.is_some_and(|s| !s.is_finite() || !(0.0..=10.0).contains(&s)) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.volley.stagger: seconds the shots spread over, from 0 to 10."
            )));
            ok = false;
        }
        if weapons.iter().any(|w| w.trim().is_empty()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.volley.weapons: weapon tags (\"musket\", \"m1\")."
            )));
            ok = false;
        }
    }
    if game.is_none() {
        if !is_tag(key) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: an ability's id uses only letters, digits and underscores."
            )));
            ok = false;
        }
        if def.remove {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: remove is for one of the game's abilities ({}); \"{key}\" is not one.",
                vanilla::GAME_ABILITIES.join(", ")
            )));
            ok = false;
        }
        if def.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: a new ability needs a name (or \"{key}\" is meant to be one of the game's: {}).",
                vanilla::GAME_ABILITIES.join(", ")
            )));
            ok = false;
        }
        if effects == 0 {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}: no ordnance, vehicle, buff, reveal, heal, reinforce, place or volley, so using it does nothing unless a mod's Lua gives it a use (QM.Abilities)."
            )));
        }
    }

    if !check_ability_kinds(label, def, diags) {
        ok = false;
    }
    if !check_place(label, &def.place, PlaceOn::Ability, diags) {
        ok = false;
    }
    for (k, v) in [
        ("weight", def.weight),
        ("cooldown", def.cooldown),
        ("minutes", def.minutes),
        ("time", def.time),
    ] {
        if v.is_some_and(|n| n < 0.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.{k}: no less than 0."
            )));
            ok = false;
        }
    }
    if let Some(t) = &def.vehicle {
        match vanilla::vehicle_spawn(t) {
            None => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.vehicle: \"{t}\" is not a vehicle the game spawns."
                )));
                ok = false;
            }
            Some((_, true)) => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.vehicle: \"{t}\" is placed at a spot by the game's own code; it can't be sent in."
                )));
                ok = false;
            }
            _ => {
                if vanilla::vehicle_side(t) != Some(Side::Allied) {
                    diags.push(ManifestDiagnostic::warning(format!(
                        "{label}.vehicle: \"{t}\" is an Axis vehicle; it comes to fight for the Axis."
                    )));
                }
            }
        }
    }
    if def.minutes.is_some() && def.vehicle.is_none() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: minutes is for a vehicle; it is left out."
        )));
    }
    if def.time.is_some() && def.buff.is_none() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: time is for a buff; it is left out."
        )));
    }
    for k in def.per_rarity.keys() {
        if !vanilla::ABILITY_PER_RARITY.contains(&k.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.per_rarity.{k}: one of {}.",
                vanilla::ABILITY_PER_RARITY.join(", ")
            )));
            ok = false;
        }
    }
    // The game's own ability runs: what of these can reach it.
    if game.is_some() && effects == 0 && !def.remove {
        if vanilla::BRIEFING_ABILITIES.contains(&key) {
            for (k, set) in [
                ("cooldown", def.cooldown.is_some()),
                ("sound", def.sound.is_some()),
                ("announce", def.announce.is_some()),
                ("per_rarity", !def.per_rarity.is_empty()),
            ] {
                if set {
                    diags.push(ManifestDiagnostic::warning(format!(
                        "{label}.{k} does nothing here: the game spends {key} before the battle, on a new draw. Take it out, or give the ability an effect of your own."
                    )));
                }
            }
        } else {
            for k in def.per_rarity.keys().filter(|k| *k != "cooldown") {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{label}.per_rarity.{k} does nothing here: it needs an effect of your own on the ability. Without one, per_rarity takes cooldown."
                )));
            }
        }
    }
    ok &= amounts_ok(&format!("{label}.cost"), def.cost.as_ref(), diags);
    if !ok {
        return None;
    }
    Some(ResolvedAbility {
        game,
        name: def.name.clone(),
        text: def.text.clone(),
        icon: None,
        weight: def.weight,
        remove: def.remove,
        cooldown: def.cooldown,
        ordnance: def.ordnance.clone(),
        vehicle: def.vehicle.clone(),
        minutes: def.minutes,
        buff: None,
        time: def.time,
        sound: def.sound.clone(),
        announce: def.announce.clone(),
        per_rarity: def.per_rarity.clone(),
        reveal: def.reveal,
        heal: def.heal.clone(),
        reinforce: def.reinforce.clone(),
        uses: def.uses,
        place: def.place.clone(),
        cost: def.cost.clone(),
        volley: match &def.volley {
            Some(VolleyDef::On(false)) | None => None,
            v => v.clone(),
        },
    })
}

/// A `cost` or `drain`: each amount more than 0. False, with an error, when one is not.
pub fn amounts_ok(
    at: &str,
    cost: Option<&BTreeMap<String, f64>>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let mut ok = true;
    for (name, n) in cost.into_iter().flatten() {
        if !n.is_finite() || *n <= 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.{name}: an amount more than 0."
            )));
            ok = false;
        }
    }
    ok
}

/// An ability's reveal, heal, reinforce and uses. False when one has an error.
fn check_ability_kinds(label: &str, def: &AbilityDef, diags: &mut Vec<ManifestDiagnostic>) -> bool {
    let mut ok = true;
    let mut err = |m: String| {
        diags.push(ManifestDiagnostic::error(m));
        ok = false;
    };
    if let Some(r) = def.reveal {
        if !(r > 0.0 && r <= 600.0) {
            err(format!(
                "{label}.reveal is seconds, more than 0 and up to 600 (the spotter plane's are 30 to 50)."
            ));
        }
    }
    if let Some(u) = def.uses {
        if !(1..=99).contains(&u) {
            err(format!("{label}.uses is from 1 to 99 a battle."));
        }
    }
    if let Some(h) = &def.heal {
        match &h.amount {
            Some(HealAmount::Word(w)) if w != "full" => err(format!(
                "{label}.heal.amount is \"full\" or health points, not \"{w}\"."
            )),
            Some(HealAmount::Points(n)) if !(*n > 0.0 && *n <= 1000.0) => err(format!(
                "{label}.heal.amount is health points, more than 0 and up to 1000."
            )),
            _ => {}
        }
        if h.radius.is_some_and(|r| r.is_nan() || r <= 0.0) {
            err(format!("{label}.heal.radius is a distance more than 0."));
        }
        if let Some(at) = &h.at {
            if !HEAL_PLACES.contains(&at.as_str()) {
                err(format!(
                    "{label}.heal.at: one of {}.",
                    HEAL_PLACES.join(", ")
                ));
            }
        }
    }
    if let Some(r) = &def.reinforce {
        if r.soldiers.is_empty() {
            err(format!(
                "{label}.reinforce.soldiers names no one: give [{{ unit, class, count }}]."
            ));
        }
        if let Some(at) = &r.at {
            if !REINFORCE_PLACES.contains(&at.as_str()) {
                err(format!(
                    "{label}.reinforce.at: one of {}.",
                    REINFORCE_PLACES.join(", ")
                ));
            }
        }
        let mut total = 0;
        for (i, e) in r.soldiers.iter().enumerate() {
            let at = format!("{label}.reinforce.soldiers[{}]", i + 1);
            let count = e.count.unwrap_or(1);
            if !(1..=20).contains(&count) {
                err(format!("{at}.count is from 1 to 20."));
            }
            total += count.max(0);
            if let Some(u) = &e.unit {
                if vanilla::spawn_tag(Side::Allied, u).is_none() {
                    let allied: Vec<&str> = vanilla::spawn_units(Side::Allied);
                    let why = if vanilla::variant_tag(Side::Axis, u).is_some() {
                        "an Axis unit; reinforcements are the player's side"
                    } else {
                        "not a unit"
                    };
                    err(format!(
                        "{at}.unit: \"{u}\" is {why} ({}).",
                        allied.join(", ")
                    ));
                }
            }
            if let Some(c) = &e.class {
                if !vanilla::is_spec(c) {
                    let all: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
                    err(format!(
                        "{at}.class: \"{c}\" is not a class ({}).",
                        all.join(", ")
                    ));
                }
            }
        }
        if total > MOST_REINFORCEMENTS {
            err(format!(
                "{label}.reinforce sends {total} soldiers; {MOST_REINFORCEMENTS} at most."
            ));
        }
    }
    ok
}

/// `[abilities]` in a mod's `qm.toml`, checked. A buff written in place is checked as a buff.
pub fn check_abilities(abilities: &BTreeMap<String, AbilityDef>) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    for (key, def) in abilities {
        let label = format!("abilities.{key}");
        let _ = resolve_ability(&label, key, def, &mut diags);
        if let Some(BuffRef::Inline(b)) = &def.buff {
            let _ = resolve_buff(&format!("{label}.buff"), key, b, &mut diags);
        }
        check_place_buffs(&label, &def.place, &mut diags);
    }
    diags
}

/// `[perks]` in a mod's `qm.toml`, checked. A buff written in place is checked as a buff.
pub fn check_perks(perks: &BTreeMap<String, PerkDef>) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    for (key, def) in perks {
        let label = format!("perks.{key}");
        let _ = resolve_perk(&label, key, def, &mut diags);
        if let Some(BuffRef::Inline(b)) = &def.buff {
            let _ = resolve_buff(&format!("{label}.buff"), key, b, &mut diags);
        }
    }
    diags
}

/// `[buffs]` in a mod's `qm.toml`, checked.
pub fn check_buffs(
    buffs: &BTreeMap<String, BuffDef>,
) -> (BTreeMap<String, ResolvedBuff>, Vec<ManifestDiagnostic>) {
    let mut diags = Vec::new();
    let mut out = BTreeMap::new();
    for (name, def) in buffs {
        if let Some(r) = resolve_buff(&format!("buffs.{name}"), name, def, &mut diags) {
            out.insert(name.clone(), r);
        }
    }
    (out, diags)
}

/// A number, or `[min, max]`: a whole number between the two, rolled each time.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Dice {
    Fixed(f64),
    Range([f64; 2]),
}

impl Dice {
    /// The smallest and largest it gives.
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Dice::Fixed(n) => (n, n),
            Dice::Range([a, b]) => (a, b),
        }
    }
}

impl WeaponBehaviour {
    /// `self`, with what `over` sets on top.
    pub fn overlay(&self, over: &WeaponBehaviour) -> WeaponBehaviour {
        WeaponBehaviour {
            ammo: over.ammo.or(self.ammo),
            when_empty: over.when_empty.or(self.when_empty),
            casing: over.casing.clone().or_else(|| self.casing.clone()),
            pellets: over.pellets.or(self.pellets),
            tracer: over.tracer.clone().or_else(|| self.tracer.clone()),
            miss_morale: over.miss_morale.or(self.miss_morale),
            breaks_trees: over.breaks_trees.or(self.breaks_trees),
            heavy_hits: over.heavy_hits.or(self.heavy_hits),
            vehicle_burst: over
                .vehicle_burst
                .clone()
                .or_else(|| self.vehicle_burst.clone()),
            gibs: over.gibs.or(self.gibs),
            armor_hit: over.armor_hit.or(self.armor_hit),
            close_range: over.close_range.or(self.close_range),
            suppressed: over.suppressed.or(self.suppressed),
            reveal_chance: over.reveal_chance.or(self.reveal_chance),
            counts_as: over.counts_as.or(self.counts_as),
            night_sight: over.night_sight.or(self.night_sight),
            fires: over.fires.clone().or_else(|| self.fires.clone()),
            fires_chance: over.fires_chance.or(self.fires_chance),
            fires_ammo: over.fires_ammo.or(self.fires_ammo),
            prone: over.prone.or(self.prone),
            melee_damage: over.melee_damage.or(self.melee_damage),
            melee_skill: over.melee_skill.or(self.melee_skill),
            melee_defense: over.melee_defense.or(self.melee_defense),
            vehicle_damage: over
                .vehicle_damage
                .clone()
                .or_else(|| self.vehicle_damage.clone()),
            buff: over.buff.clone().or_else(|| self.buff.clone()),
            cost: over.cost.clone().or_else(|| self.cost.clone()),
            ranged: over.ranged.or(self.ranged),
            charge: over.charge.or(self.charge),
            reload_time: over.reload_time.or(self.reload_time),
            muzzle_smoke: over.muzzle_smoke.or(self.muzzle_smoke),
            volley_stagger: over.volley_stagger.or(self.volley_stagger),
            noise: over.noise.or(self.noise),
            beam: over.beam.clone().or_else(|| self.beam.clone()),
            obstruction: over.obstruction.or(self.obstruction),
            pose: over.pose.clone().or_else(|| self.pose.clone()),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == WeaponBehaviour::default()
    }

    /// Changes the ammo: `ammo` or `when_empty`.
    pub fn changes_ammo(&self) -> bool {
        self.ammo.is_some() || self.when_empty.is_some()
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ammo: Option<i64>,
    #[serde(rename = "maxAmmo", skip_serializing_if = "Option::is_none")]
    pub max_ammo: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recoil: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bulk: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rof: Option<f64>,
    #[serde(rename = "rofTime", skip_serializing_if = "Option::is_none")]
    pub rof_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jam: Option<f64>,
    #[serde(rename = "rgCapable", skip_serializing_if = "Option::is_none")]
    pub rg_capable: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolEdit {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
    /// How many times an entry is in the pool, so how often it comes up (0 takes it out).
    #[serde(default)]
    pub weights: BTreeMap<String, u32>,
    /// The whole pool, in place of the game's (with `weights` and `add` on top).
    pub only: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClassBonus {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_health: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hth_damage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detect_range: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mine_detect_range: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassDef {
    pub name: Option<String>,
    pub description: Option<String>,
    pub start_weapon: Option<String>,
    pub unlocks: Option<Vec<String>>,
    pub bonus: Option<ClassBonus>,
    pub skills: Option<Vec<String>>,
    pub icon: Option<String>,
    /// Held by every soldier of the class.
    pub buff: Option<BuffRef>,
    /// The class's look: frames every soldier of the class is drawn with, ahead of his unit's.
    pub folder: Option<String>,
    #[serde(default)]
    pub frames: BTreeMap<String, String>,
    /// The units the class's look is drawn on (and the units that wear their art); every unit
    /// unless set.
    pub units: Option<Vec<String>>,
    /// Each frame of the look drawn at its file's own size, as `own_size` on a unit does.
    #[serde(default)]
    pub own_size: bool,
    /// Frame -> where the look's launcher is held; the soldier's unit's unless set.
    #[serde(default)]
    pub hold: BTreeMap<String, HoldValue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NameFormat {
    /// `"A. Ivanov"`, like vanilla.
    #[default]
    Initial,
    /// `"Pyotr Ivanov"`, needs first names.
    Full,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamePool {
    pub first: Option<Vec<String>>,
    pub last: Option<Vec<String>>,
    pub first_file: Option<String>,
    pub last_file: Option<String>,
    pub format: Option<NameFormat>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesDef {
    pub first: Option<Vec<String>>,
    pub last: Option<Vec<String>>,
    pub first_file: Option<String>,
    pub last_file: Option<String>,
    pub format: Option<NameFormat>,
    pub vehicles: Option<Vec<String>>,
    pub vehicles_file: Option<String>,
    pub french: Option<NamePool>,
    /// Names for one of the units, by its name (`grunt`, `para`, `french`); [`NAMED_UNITS`].
    pub units: Option<BTreeMap<String, NamePool>>,
}

/// The Allied units the game names with a function of their own, so each can have its own
/// names: `grunt` (createGrunt's firstNamer), `para` (batiseurAirborne) and `french`
/// (frenchNamer). The base soldiers take `[names]` itself.
pub const NAMED_UNITS: &[&str] = &["grunt", "para", "french"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoicesDef {
    pub folder: Option<String>,
    pub fill_missing: Option<bool>,
    #[serde(default)]
    pub map: BTreeMap<String, String>,
    #[serde(default)]
    pub dirs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleDef {
    pub reskin: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub turret: Option<String>,
    pub driver: Option<String>,
    pub gunner: Option<String>,
    pub icon: Option<String>,
    pub husk: Option<String>,
    pub debris: Option<String>,
    #[serde(default)]
    pub parts: BTreeMap<String, String>,
    pub call_signs: Option<Vec<String>>,
    pub call_signs_file: Option<String>,
    #[serde(default)]
    pub stats: BTreeMap<String, Dice>,
    #[serde(default)]
    pub scale: BTreeMap<String, f64>,
    pub deflect: Option<f64>,
    pub deflect_behind: Option<f64>,
    /// How much of a hit's damage it takes from each side.
    pub damage_from: Option<DamageFrom>,
    pub swap: Option<VehicleSwap>,
    /// With variants: how often the vehicle spawns as itself among them (0 unless set).
    pub weight: Option<f64>,
    /// Images drawn on the vehicle over the game's own.
    pub overlays: Option<Vec<OverlayDef>>,
    /// The ordnance its main gun's shots leave as ("" for the game's gun).
    pub fires: Option<String>,
    /// `[x, y]` from the middle of the vehicle, as `offset`: where `fires` leaves the gun.
    pub muzzle: Option<[f64; 2]>,
    /// Turrets on its body, its turret or each other, which turn and fire on their own.
    pub turrets: Option<Vec<TurretDef>>,
    /// Soldiers who ride in it and get out at the front.
    pub dismounts: Option<DismountsDef>,
    /// Its main gun fixed in the hull: the whole vehicle turns to its target.
    pub fixed_gun: Option<bool>,
    /// What the shots of the game's own machine guns on it look like.
    pub machine_gun: Option<GunLook>,
    /// And its main gun's.
    pub main_gun: Option<GunLook>,
}

/// `[[vehicle_variants]]`: another look and numbers for one of the side's vehicles, drawn by
/// weight as it spawns. It behaves as the vehicle it is a variant of.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleVariantDef {
    /// The game vehicle's tag.
    pub of: String,
    pub id: String,
    pub weight: Option<f64>,
    pub name: Option<String>,
    pub body: Option<String>,
    pub turret: Option<String>,
    pub driver: Option<String>,
    pub gunner: Option<String>,
    pub icon: Option<String>,
    pub husk: Option<String>,
    pub debris: Option<String>,
    #[serde(default)]
    pub parts: BTreeMap<String, String>,
    pub call_signs: Option<Vec<String>>,
    pub call_signs_file: Option<String>,
    #[serde(default)]
    pub stats: BTreeMap<String, Dice>,
    #[serde(default)]
    pub scale: BTreeMap<String, f64>,
    pub deflect: Option<f64>,
    pub deflect_behind: Option<f64>,
    /// How much of a hit's damage it takes from each side.
    pub damage_from: Option<DamageFrom>,
    /// Images drawn on the variant over the game's own, in place of its vehicle's.
    pub overlays: Option<Vec<OverlayDef>>,
    /// The ordnance its main gun's shots leave as ("" for the game's gun).
    pub fires: Option<String>,
    /// `[x, y]` from the middle of the vehicle: where `fires` leaves the gun.
    pub muzzle: Option<[f64; 2]>,
    /// Turrets in place of its vehicle's.
    pub turrets: Option<Vec<TurretDef>>,
    /// Soldiers who ride in it and get out at the front, in place of its vehicle's.
    pub dismounts: Option<DismountsDef>,
    /// Its main gun fixed in the hull, or (false) in the turret again.
    pub fixed_gun: Option<bool>,
    /// What the shots of the game's own machine guns on it look like.
    pub machine_gun: Option<GunLook>,
    /// And its main gun's.
    pub main_gun: Option<GunLook>,
}

/// A vehicle variant, checked: its images by the game sprite's part (`Body`, `_husk` ...).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedVehicleVariant {
    pub of: String,
    pub id: String,
    pub weight: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Part (`Body`, `Turret`, `_husk`, `SecondTurret1` ...) -> image.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub debris: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub call_signs: Vec<String>,
    #[serde(flatten)]
    pub tweak: ResolvedVehicleTweak,
    /// Its overlays, files relative to the faction's folder; `Some([])` takes its vehicle's away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Vec<ResolvedOverlay>>,
    /// The ordnance its main gun's shots leave as: the faction's under its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muzzle: Option<[f64; 2]>,
    /// Its turrets, parents first, files relative to the faction's folder and a gun's fires
    /// resolved; `Some([])` takes its vehicle's away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turrets: Option<Vec<TurretDef>>,
    /// Soldiers who ride in it and get out at the front.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dismounts: Option<ResolvedDismounts>,
}

/// What the game sends in place of a vehicle: one vehicle (or "none"), or several by weight.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum VehicleSwap {
    To(String),
    Weights(BTreeMap<String, u32>),
}

/// `damage_from` on a vehicle: how much of a hit's damage it takes from each side, times what it
/// is (1 unless set).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DamageFrom {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub front: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rear: Option<f64>,
}

/// A game vehicle's numbers and behaviour, from a mod's `qm.toml` (`[vehicles.<tag>]`, or
/// `all`, `allied`, `axis` for every vehicle, or a side's).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleTweak {
    #[serde(default)]
    pub stats: BTreeMap<String, Dice>,
    #[serde(default)]
    pub scale: BTreeMap<String, f64>,
    pub deflect: Option<f64>,
    pub deflect_behind: Option<f64>,
    /// How much of a hit's damage it takes from each side.
    pub damage_from: Option<DamageFrom>,
    pub swap: Option<VehicleSwap>,
    pub call_signs: Option<Vec<String>>,
    /// How often it comes as itself among its variants.
    pub weight: Option<f64>,
    /// qm.toml only: an image file in the mod, the wreck the vehicle leaves.
    pub wreck: Option<String>,
    /// Images drawn on the vehicle over the game's own.
    pub overlays: Option<Vec<OverlayDef>>,
    /// The ordnance its main gun's shots leave as ("" for the game's gun).
    pub fires: Option<String>,
    /// `[x, y]` from the middle of the vehicle, as `offset`: where `fires` leaves the gun.
    pub muzzle: Option<[f64; 2]>,
    /// Turrets on its body, its turret or each other, which turn and fire on their own.
    pub turrets: Option<Vec<TurretDef>>,
    /// Soldiers who ride in it and get out at the front.
    pub dismounts: Option<DismountsDef>,
    /// Its main gun fixed in the hull: the whole vehicle turns to its target.
    pub fixed_gun: Option<bool>,
    /// What the shots of the game's own machine guns on it look like.
    pub machine_gun: Option<GunLook>,
    /// And its main gun's.
    pub main_gun: Option<GunLook>,
}

/// `overlays`: an image drawn on a vehicle over the game's own, such as a hatch, a
/// machine gun that turns to its target, or a rotor.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct OverlayDef {
    /// An image file in the mod.
    pub file: String,
    /// [width, height] in game pixels (the file's own size).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// [x, y] game pixels from the middle of the vehicle's image, right and down as the image
    /// lies: where the overlay's pivot sits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// [x, y] game pixels from the middle of the overlay: the point it turns about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f64; 2]>,
    /// Degrees a second it turns on its own (a rotor).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spin: Option<f64>,
    /// body, turret or target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    /// above_body, above_turret or top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// always, moving, stopped or firing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// firing: any, main or coax.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gun: Option<String>,
    /// firing: the seconds it shows after a shot (0.15).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<f64>,
    /// target: how near an enemy it turns to (600).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    /// target: degrees a second it turns (180).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_rate: Option<f64>,
}

/// An overlay, checked; `file` as the caller resolves it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedOverlay {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spin: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gun: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_rate: Option<f64>,
}

/// What an overlay turns with.
pub const OVERLAY_FOLLOWS: &[&str] = &["body", "turret", "target"];
/// Where an overlay is drawn among the vehicle's images.
pub const OVERLAY_LAYERS: &[&str] = &["above_body", "above_turret", "top"];
/// When an overlay shows: manned and unmanned are while the vehicle's gunner is in, or out.
pub const OVERLAY_WHEN: &[&str] = &[
    "always", "moving", "stopped", "firing", "manned", "unmanned",
];
/// Which gun's shots a firing overlay shows for.
pub const OVERLAY_GUNS: &[&str] = &["any", "main", "coax"];

/// Checks a vehicle's `fires` and `muzzle` (the caller resolves the id): a muzzle is finite
/// numbers and goes with `fires`. Returns them as kept.
pub fn check_fires(
    label: &str,
    fires: Option<&str>,
    muzzle: Option<[f64; 2]>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> (Option<String>, Option<[f64; 2]>) {
    let mut muzzle = muzzle;
    if muzzle.is_some_and(|m| m.iter().any(|n| !n.is_finite())) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.muzzle: [x, y] in game pixels."
        )));
        muzzle = None;
    }
    let fires = fires.map(|s| s.trim().to_string());
    if fires.is_none() && muzzle.is_some() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}.muzzle: it is where fires leaves the gun, and there is no fires; left out."
        )));
        muzzle = None;
    }
    (fires, muzzle)
}

/// Checks a vehicle's overlays (each file's name too; the caller checks it is there): the
/// good ones, each with its place in the list.
pub fn resolve_overlays(
    label: &str,
    list: &[OverlayDef],
    diags: &mut Vec<ManifestDiagnostic>,
) -> Vec<(usize, ResolvedOverlay)> {
    let mut out = Vec::new();
    for (i, o) in list.iter().enumerate() {
        let at = format!("{label}.overlays[{i}]");
        let mut ok = true;
        let mut err = |m: String| {
            diags.push(ManifestDiagnostic::error(m));
            ok = false;
        };
        if !vanilla::IMAGE_EXTS
            .iter()
            .any(|e| o.file.to_ascii_lowercase().ends_with(&format!(".{e}")))
        {
            err(format!(
                "{at}.file: \"{}\" is not an image file (png, jpg or bmp).",
                o.file
            ));
        }
        for (key, v, allowed) in [
            ("follows", &o.follows, OVERLAY_FOLLOWS),
            ("layer", &o.layer, OVERLAY_LAYERS),
            ("when", &o.when, OVERLAY_WHEN),
            ("gun", &o.gun, OVERLAY_GUNS),
        ] {
            if let Some(v) = v {
                if !allowed.contains(&v.as_str()) {
                    err(format!(
                        "{at}.{key}: \"{v}\" is not one of {}.",
                        allowed.join(", ")
                    ));
                }
            }
        }
        if o.size
            .is_some_and(|s| s[0].is_nan() || s[1].is_nan() || s[0] <= 0.0 || s[1] <= 0.0)
        {
            err(format!("{at}.size: [width, height], both more than 0."));
        }
        for (key, v) in [
            ("flash", o.flash),
            ("range", o.range),
            ("turn_rate", o.turn_rate),
        ] {
            if v.is_some_and(|v| v.is_nan() || v <= 0.0) {
                err(format!("{at}.{key}: more than 0."));
            }
        }
        let numbers = [o.size, o.offset, o.pivot]
            .iter()
            .flatten()
            .flatten()
            .chain([o.spin, o.flash, o.range, o.turn_rate].iter().flatten())
            .all(|v| v.is_finite());
        if !numbers {
            err(format!("{at}: a number is not a finite number."));
        }
        let target = o.follows.as_deref() == Some("target");
        let firing = o.when.as_deref() == Some("firing");
        if !target && (o.range.is_some() || o.turn_rate.is_some()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: range and turn_rate are for follows = \"target\"; left unused."
            )));
        }
        if !firing && (o.flash.is_some() || o.gun.is_some()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: flash and gun are for when = \"firing\"; left unused."
            )));
        }
        if ok {
            out.push((
                i,
                ResolvedOverlay {
                    file: o.file.clone(),
                    size: o.size,
                    offset: o.offset,
                    pivot: o.pivot,
                    spin: o.spin,
                    follows: o.follows.clone(),
                    layer: o.layer.clone(),
                    when: o.when.clone(),
                    gun: o.gun.clone(),
                    flash: o.flash,
                    range: o.range,
                    turn_rate: o.turn_rate,
                },
            ));
        }
    }
    out
}

/// `turrets`: a turret on a vehicle (on its body, on the game's turret or on another of its
/// turrets) that travels with what it sits on and may turn and fire on its own. Checked, it is
/// handed on as it is, with `file` as the caller resolves it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct TurretDef {
    /// Its name among the vehicle's turrets, which a child's `parent` names.
    pub id: String,
    /// body (the default), turret (the game's) or another turret's id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// An image file in the mod; none for a bare mount.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// [width, height] in game pixels (the file's own size).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// [x, y] game pixels from its parent's pivot, in its parent's frame: where its pivot sits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// [x, y] game pixels from the middle of its image: the point it turns about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f64; 2]>,
    /// Degrees from its parent's front it rests at (0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facing: Option<f64>,
    /// parent (the default: it points as its parent) or target (it turns to its own).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aims: Option<String>,
    /// [from, to]: degrees from its rest it may turn within.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc: Option<[f64; 2]>,
    /// Degrees a second it turns (120).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_rate: Option<f64>,
    /// How near an enemy it takes as a target (600).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    /// any, soldiers or vehicles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<String>,
    /// above_body, above_turret or top; its parent's unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// When its image shows: always (the default), manned or unmanned (while the vehicle's
    /// gunner is in, or out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// A gun on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gun: Option<TurretGunDef>,
}

/// A turret's `gun`: an ordnance (`fires`), else a machine gun.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct TurretGunDef {
    /// The ordnance each shot leaves as; none for a machine gun.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires: Option<String>,
    /// A machine gun's hit, in percent of the game's (100).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<f64>,
    /// [min, max] rounds a burst.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst: Option<[u32; 2]>,
    /// Seconds between rounds in a burst.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    /// Seconds between bursts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload: Option<f64>,
    /// Rounds it carries; none for no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ammo: Option<u32>,
    /// [x, y] from its turret's pivot, in the turret's frame: where the rounds leave.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muzzle: Option<[f64; 2]>,
    /// Degrees its target must be within of where it points for it to fire (10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cone: Option<f64>,
    /// A game sound's name (a mod's new sound is one); the game's machine-gun sounds unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// Whose place has to be manned for it to fire: gunner (the default), driver, any or none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crew: Option<String>,
    /// A flamethrower in place of a machine gun.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flame: Option<FlameDef>,
    /// A machine gun's shots: a line from the muzzle to where each ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam: Option<BeamDef>,
    /// The tracer its misses leave.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracer: Option<Look<Tracer>>,
    /// The casing each shot drops.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub casing: Option<Look<Casing>>,
}

/// A turret gun's `flame`: what one puff reaches.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct FlameDef {
    /// Pixels it reaches (300, as the game's flamethrower).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    /// Degrees either side of straight ahead (20).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cone: Option<f64>,
    /// Pixels either side at the nozzle (15).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The chance in 100 a puff sets a soldier in it alight (35).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    /// Its own side's soldiers burn too (true).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub friendly: Option<bool>,
}

/// How a turret points.
pub const TURRET_AIMS: &[&str] = &["parent", "target"];
/// Whose place has to be manned for a turret's gun to fire.
pub const GUN_CREW: &[&str] = &["gunner", "driver", "any", "none"];
/// What a turret takes as a target.
pub const TURRET_TARGETS: &[&str] = &["any", "soldiers", "vehicles"];
/// When a turret's image shows.
pub const TURRET_WHEN: &[&str] = &["always", "manned", "unmanned"];
/// The parents every vehicle has: its body and the game's turret.
pub const TURRET_ROOTS: &[&str] = &["body", "turret"];

/// Checks a vehicle's turrets (each file's name too; the caller checks it is there, and
/// resolves a gun's `fires`): the good ones, parents before their children, each with its
/// place in the list. A turret whose parent is left out is left out too.
pub fn resolve_turrets(
    label: &str,
    list: &[TurretDef],
    diags: &mut Vec<ManifestDiagnostic>,
) -> Vec<(usize, TurretDef)> {
    let mut good: Vec<(usize, TurretDef)> = Vec::new();
    let mut ids = BTreeSet::new();
    for (i, t) in list.iter().enumerate() {
        let at = format!("{label}.turrets[{i}]");
        let mut ok = true;
        let mut err = |m: String| {
            diags.push(ManifestDiagnostic::error(m));
            ok = false;
        };
        let id = t.id.trim();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            err(format!(
                "{at}.id: \"{}\" is letters, digits, _ and - only.",
                t.id
            ));
        } else if TURRET_ROOTS.contains(&id) {
            err(format!(
                "{at}.id: \"{id}\" names the vehicle's own body or turret; give the turret another id."
            ));
        } else if !ids.insert(id.to_string()) {
            err(format!("{at}.id: \"{id}\" is used by another turret."));
        }
        if let Some(f) = &t.file {
            if !vanilla::IMAGE_EXTS
                .iter()
                .any(|e| f.to_ascii_lowercase().ends_with(&format!(".{e}")))
            {
                err(format!(
                    "{at}.file: \"{f}\" is not an image file (png, jpg or bmp)."
                ));
            }
        }
        for (key, v, allowed) in [
            ("aims", &t.aims, TURRET_AIMS),
            ("targets", &t.targets, TURRET_TARGETS),
            ("layer", &t.layer, OVERLAY_LAYERS),
            ("when", &t.when, TURRET_WHEN),
        ] {
            if let Some(v) = v {
                if !allowed.contains(&v.as_str()) {
                    err(format!(
                        "{at}.{key}: \"{v}\" is not one of {}.",
                        allowed.join(", ")
                    ));
                }
            }
        }
        if t.size
            .is_some_and(|s| s[0].is_nan() || s[1].is_nan() || s[0] <= 0.0 || s[1] <= 0.0)
        {
            err(format!("{at}.size: [width, height], both more than 0."));
        }
        for (key, v) in [("turn_rate", t.turn_rate), ("range", t.range)] {
            if v.is_some_and(|v| v.is_nan() || v <= 0.0) {
                err(format!("{at}.{key}: more than 0."));
            }
        }
        if let Some([from, to]) = t.arc {
            if from.is_nan() || to.is_nan() || from > to || to - from > 360.0 {
                err(format!(
                    "{at}.arc: [from, to] in degrees from where it rests, from no more than to, at most 360 apart."
                ));
            }
        }
        let numbers = [t.size, t.offset, t.pivot, t.arc]
            .iter()
            .flatten()
            .flatten()
            .chain([t.facing, t.turn_rate, t.range].iter().flatten())
            .all(|v| v.is_finite());
        if !numbers {
            err(format!("{at}: a number is not a finite number."));
        }
        if let Some(g) = &t.gun {
            let at = format!("{at}.gun");
            if g.fires.as_deref().is_some_and(|f| f.trim().is_empty()) {
                err(format!(
                    "{at}.fires: an ordnance id; leave fires out for a machine gun."
                ));
            }
            if g.burst.is_some_and(|[a, b]| a == 0 || a > b) {
                err(format!(
                    "{at}.burst: [min, max] rounds, at least 1, min no more than max."
                ));
            }
            if g.ammo == Some(0) {
                err(format!("{at}.ammo: at least 1; leave it out for no limit."));
            }
            for (key, v) in [
                ("damage", g.damage),
                ("interval", g.interval),
                ("reload", g.reload),
            ] {
                if v.is_some_and(|v| !v.is_finite() || v <= 0.0) {
                    err(format!("{at}.{key}: a number more than 0."));
                }
            }
            if g.cone
                .is_some_and(|c| !c.is_finite() || c <= 0.0 || c > 180.0)
            {
                err(format!("{at}.cone: degrees, more than 0 and up to 180."));
            }
            if g.muzzle.is_some_and(|m| m.iter().any(|n| !n.is_finite())) {
                err(format!("{at}.muzzle: [x, y] in game pixels."));
            }
            if g.sound.as_deref().is_some_and(|s| s.trim().is_empty()) {
                err(format!("{at}.sound: a game sound's name."));
            }
            if let Some(c) = g.crew.as_deref().filter(|c| !GUN_CREW.contains(c)) {
                err(format!(
                    "{at}.crew: \"{c}\" is not one of {}.",
                    GUN_CREW.join(", ")
                ));
            }
            if let Some(f) = &g.flame {
                let bad = |v: Option<f64>, lo: f64, hi: f64| {
                    v.is_some_and(|v| !v.is_finite() || v < lo || v > hi)
                };
                if bad(f.range, 1.0, 5000.0) {
                    err(format!("{at}.flame.range: pixels, 1 to 5000."));
                }
                if bad(f.cone, 0.0, 85.0) {
                    err(format!(
                        "{at}.flame.cone: degrees either side of straight ahead, 0 to 85."
                    ));
                }
                if bad(f.width, 0.0, 500.0) {
                    err(format!("{at}.flame.width: pixels, 0 to 500."));
                }
                if bad(f.chance, 0.0, 100.0) {
                    err(format!("{at}.flame.chance: a chance in 100."));
                }
                if g.fires.is_some() || g.damage.is_some() || g.cone.is_some() {
                    diags.push(ManifestDiagnostic::warning(format!(
                        "{at}: fires, damage and cone are not a flamethrower's; left unused."
                    )));
                }
            }
            looks::check_looks(
                &at,
                g.beam.as_ref(),
                g.tracer.as_ref(),
                g.casing.as_ref(),
                &|_| true,
                diags,
            );
            if (g.fires.is_some() || g.flame.is_some())
                && (g.beam.is_some() || g.tracer.is_some() || g.casing.is_some())
            {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}: beam, tracer and casing are a machine gun's; an ordnance flies as its sprite. Left unused."
                )));
            }
            if g.fires.is_some() && g.damage.is_some() {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.damage: is a machine gun's; an ordnance does its own. Left unused."
                )));
            }
        }
        let target = t.aims.as_deref() == Some("target");
        if !target && (t.arc.is_some() || t.turn_rate.is_some()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: arc and turn_rate are for aims = \"target\"; left unused."
            )));
        }
        if ok {
            let mut t = t.clone();
            t.id = id.to_string();
            good.push((i, t));
        }
    }
    // Parents first: a turret goes in once its parent is in. What is left has a parent that is
    // not there, or is part of a loop.
    let mut out: Vec<(usize, TurretDef)> = Vec::new();
    let mut placed: BTreeSet<String> = TURRET_ROOTS.iter().map(|s| s.to_string()).collect();
    loop {
        let before = out.len();
        good.retain(|(i, t)| {
            let parent = t.parent.as_deref().unwrap_or("body");
            if placed.contains(parent) {
                placed.insert(t.id.clone());
                out.push((*i, t.clone()));
                false
            } else {
                true
            }
        });
        if out.len() == before {
            break;
        }
    }
    let left: BTreeSet<&str> = good.iter().map(|(_, t)| t.id.as_str()).collect();
    for (i, t) in &good {
        let parent = t.parent.as_deref().unwrap_or("body");
        let why = if parent == t.id {
            "is the turret itself".to_string()
        } else if left.contains(parent) {
            format!("\"{parent}\" sits on it, directly or through others (a loop)")
        } else if list.iter().any(|o| o.id.trim() == parent) {
            format!("\"{parent}\" is left out")
        } else {
            format!("\"{parent}\" is not body, turret or one of its turrets' ids")
        };
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.turrets[{i}].parent: {why}; the turret is left out."
        )));
    }
    for (i, t) in &out {
        let parent_of = out
            .iter()
            .any(|(_, c)| c.parent.as_deref() == Some(t.id.as_str()));
        if t.file.is_none() && t.gun.is_none() && !parent_of {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.turrets[{i}] ({}): no file, no gun and no turret on it, so it shows and does nothing.",
                t.id
            )));
        }
        // range and targets choose a target, and are handed down to the turrets on it.
        if t.aims.as_deref() != Some("target")
            && t.gun.is_none()
            && !parent_of
            && (t.range.is_some() || t.targets.is_some())
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.turrets[{i}]: range and targets are for a turret that aims at a target, has a gun or has turrets on it; left unused."
            )));
        }
    }
    out
}

/// A vehicle's numbers and behaviour, checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedVehicleTweak {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<String, Dice>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub scale: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deflect: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deflect_behind: Option<f64>,
    /// How much of a hit's damage it takes from each side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage_from: Option<DamageFrom>,
    /// Tag (or "none") -> weight; empty when the vehicle is not swapped.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub swap: BTreeMap<String, u32>,
    /// Its main gun fixed in the hull.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_gun: Option<bool>,
    /// What the shots of the game's own guns on it look like.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine_gun: Option<GunLook>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_gun: Option<GunLook>,
}

impl ResolvedVehicleTweak {
    /// Takes `machine_gun` and `main_gun` in, checked.
    pub fn guns(
        &mut self,
        label: &str,
        machine_gun: Option<&GunLook>,
        main_gun: Option<&GunLook>,
        exists: &dyn Fn(&str) -> bool,
        diags: &mut Vec<ManifestDiagnostic>,
    ) {
        for (key, look, main) in [
            ("machine_gun", machine_gun, false),
            ("main_gun", main_gun, true),
        ] {
            let Some(g) = look else { continue };
            looks::check_gun_look(&format!("{label}.{key}"), g, main, exists, diags);
            if main {
                self.main_gun = Some(g.clone());
            } else {
                self.machine_gun = Some(g.clone());
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.stats.is_empty()
            && self.scale.is_empty()
            && self.deflect.is_none()
            && self.deflect_behind.is_none()
            && self.damage_from.is_none()
            && self.swap.is_empty()
            && self.fixed_gun.is_none()
            && self.machine_gun.is_none()
            && self.main_gun.is_none()
    }
}

/// The keys `[vehicles.<tag>]` in qm.toml takes besides a tag.
pub const VEHICLE_GROUPS: &[&str] = &["all", "allied", "axis"];

/// `dismounts` on a vehicle: soldiers who ride in it and get out at the front, one at a time
/// as it meets the enemy, as the game's trucks drop theirs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DismountsDef {
    /// Their unit, as `[units.<unit>]` names it on the vehicle's side.
    pub unit: String,
    /// How many ride in it as it comes: a number, or `[min, max]`. Unset: as many as the game
    /// puts in it (none in a vehicle the game fills with nobody).
    pub count: Option<waves::WaveCount>,
    /// Of those still in it when it is destroyed, how many in 100 are blown apart (25, as in the
    /// game's trucks); the rest leave a body.
    pub gibs: Option<f64>,
}

/// `dismounts`, checked: the unit by its `[units]` name, the count as `[min, max]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedDismounts {
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gibs: Option<f64>,
}

/// The Allied units that can ride and get out: the ones the game makes as soldiers of the AI
/// (`base` the GIs, `grunt`, `para`, `french`). Every Axis unit can.
pub const DISMOUNT_UNITS_ALLIED: &[&str] = &["base", "grunt", "para", "french"];

/// Checks a vehicle's `dismounts` (`tag`, or all, allied, axis): a unit of the vehicle's side
/// that the game makes soldiers of, and a count.
pub fn check_dismounts(
    label: &str,
    tag: &str,
    d: &DismountsDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedDismounts> {
    let side = match tag {
        "allied" => Some(Side::Allied),
        "axis" => Some(Side::Axis),
        _ => vanilla::vehicle_side(tag),
    };
    let allied = DISMOUNT_UNITS_ALLIED.contains(&d.unit.as_str());
    let axis = vanilla::variants(Side::Axis)
        .iter()
        .any(|(n, _)| *n == d.unit);
    let axis_names = || {
        vanilla::variants(Side::Axis)
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let ok = match side {
        Some(Side::Allied) => allied,
        Some(Side::Axis) => axis,
        None => allied || axis,
    };
    if !ok {
        let names = match side {
            Some(Side::Allied) => DISMOUNT_UNITS_ALLIED.join(", "),
            Some(Side::Axis) => axis_names(),
            None => format!("{}; {}", DISMOUNT_UNITS_ALLIED.join(", "), axis_names()),
        };
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.dismounts.unit: \"{}\" is not a unit that rides in this vehicle; one of: {names}.",
            d.unit
        )));
        return None;
    }
    let count = match d.count {
        None => None,
        Some(c) => {
            let [lo, hi] = match c {
                waves::WaveCount::One(n) => [n, n],
                waves::WaveCount::Range(r) => r,
            };
            if lo < 0 || hi < lo || hi < 1 {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.dismounts.count: a number of 1 or more, or [min, max] with 0 <= min <= max and max of 1 or more."
                )));
                return None;
            }
            if hi > 20 {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{label}.dismounts.count: more than 20 in one vehicle; the game's deuce carries up to 10."
                )));
            }
            Some([lo as u32, hi.min(1000) as u32])
        }
    };
    if d.gibs.is_some_and(|g| !(0.0..=100.0).contains(&g)) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}.dismounts.gibs: a percent from 0 to 100."
        )));
        return None;
    }
    Some(ResolvedDismounts {
        unit: d.unit.clone(),
        count,
        gibs: d.gibs,
    })
}

/// Checks stats, scale, deflect and swap for a vehicle (`tag`, or a group). `side` is the
/// faction's, for a faction's vehicle.
#[allow(clippy::too_many_arguments)]
pub fn resolve_vehicle_tweak(
    label: &str,
    tag: &str,
    stats: &BTreeMap<String, Dice>,
    scale: &BTreeMap<String, f64>,
    deflect: Option<f64>,
    deflect_behind: Option<f64>,
    damage_from: Option<&DamageFrom>,
    swap: Option<&VehicleSwap>,
    fixed_gun: Option<bool>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> ResolvedVehicleTweak {
    let stat_list = || {
        vanilla::VEHICLE_STATS
            .iter()
            .map(|(n, _, _)| *n)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let no_effect = |table: &str, k: &str| {
        let help = if k == "max_passengers" {
            " dismounts sets the riders."
        } else {
            ""
        };
        ManifestDiagnostic::warning(format!(
            "{label}.{table}.{k}: no effect, as the game never goes by this number for a vehicle. Leave it out.{help}"
        ))
    };
    let mut out = ResolvedVehicleTweak::default();
    for (k, d) in stats {
        if !vanilla::is_vehicle_stat(k) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.{k}: not a vehicle number; one of: {}.",
                stat_list()
            )));
            continue;
        }
        let (lo, hi) = d.bounds();
        if lo > hi {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.{k}: [{lo}, {hi}] has its smaller number second."
            )));
            continue;
        }
        if lo < 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.{k}: no less than 0."
            )));
            continue;
        }
        if hi > 100.0 && vanilla::VEHICLE_CHANCES.contains(&k.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.{k}: a chance in 100, so no more than 100."
            )));
            continue;
        }
        if k == "armor" && !(lo == 1.0 || lo == 2.0) | !(hi == 1.0 || hi == 2.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.armor: 1 (soft-skinned) or 2 (armoured)."
            )));
            continue;
        }
        // A max_morale of 97 is the game's mark for a flamethrower bike or a grenadier truck.
        if vanilla::VEHICLE_STATS_WITHOUT_EFFECT.contains(&k.as_str())
            && !(k == "max_morale" && lo == 97.0 && hi == 97.0)
        {
            diags.push(no_effect("stats", k));
        }
        out.stats.insert(k.clone(), *d);
    }
    for (k, f) in scale {
        if !vanilla::is_vehicle_stat(k) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.scale.{k}: not a vehicle number; one of: {}.",
                stat_list()
            )));
            continue;
        }
        if *f < 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.scale.{k}: a multiplier no less than 0 (1.2 is 20% more)."
            )));
            continue;
        }
        if vanilla::VEHICLE_STATS_WITHOUT_EFFECT.contains(&k.as_str()) {
            diags.push(no_effect("scale", k));
        } else if out.stats.contains_key(k) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}: {k} is in both stats and scale; scale multiplies the stats value."
            )));
        }
        out.scale.insert(k.clone(), *f);
    }
    for (key, v) in [("deflect", deflect), ("deflect_behind", deflect_behind)] {
        if let Some(p) = v {
            if !(0.0..=100.0).contains(&p) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.{key}: a percent from 0 to 100."
                )));
                continue;
            }
            if key == "deflect" {
                out.deflect = Some(p);
            } else {
                out.deflect_behind = Some(p);
            }
        }
    }
    if let Some(d) = damage_from {
        let sides = [("front", d.front), ("side", d.side), ("rear", d.rear)];
        if sides.iter().all(|(_, v)| v.is_none()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}.damage_from names no side: give front, side or rear."
            )));
        }
        let mut good = true;
        for (side, v) in sides {
            if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.damage_from.{side}: a multiplier no less than 0 (0.5 is half the damage)."
                )));
                good = false;
            }
        }
        if good {
            out.damage_from = Some(d.clone());
        }
    }
    if fixed_gun == Some(true)
        && !VEHICLE_GROUPS.contains(&tag)
        && !vanilla::TURRET_GUN_VEHICLES.contains(&tag)
    {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}.fixed_gun: \"{tag}\" has no main gun in a turret to fix, so this does nothing; the ones that do are {}.",
            vanilla::TURRET_GUN_VEHICLES.join(", ")
        )));
    }
    out.fixed_gun = fixed_gun;
    if let Some(sw) = swap {
        let group = VEHICLE_GROUPS.contains(&tag);
        let from = vanilla::vehicle_spawn(tag);
        if group {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.swap: only one vehicle can be swapped, not \"{tag}\"."
            )));
        } else if from.is_none() {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.swap: the game never spawns \"{tag}\" with a function of its own, so it can't be swapped."
            )));
        } else {
            let weights: BTreeMap<String, u32> = match sw {
                VehicleSwap::To(t) => [(t.clone(), 1)].into_iter().collect(),
                VehicleSwap::Weights(w) => w.clone(),
            };
            let mut ok = true;
            for (to, w) in &weights {
                if to == "none" || to == tag {
                    continue;
                }
                match vanilla::vehicle_spawn(to) {
                    None => {
                        diags.push(ManifestDiagnostic::error(format!(
                            "{label}.swap: \"{to}\" is not a vehicle the game spawns; one of the vehicle tags, or \"none\"."
                        )));
                        ok = false;
                    }
                    Some((_, xy)) if Some(xy) != from.map(|f| f.1) => {
                        diags.push(ManifestDiagnostic::error(format!(
                            "{label}.swap: \"{to}\" is placed at a spot when it spawns and \"{tag}\" is not (or the other way round), so one can't stand in for the other."
                        )));
                        ok = false;
                    }
                    _ => {
                        if vanilla::vehicle_side(to) != vanilla::vehicle_side(tag) {
                            diags.push(ManifestDiagnostic::warning(format!(
                                "{label}.swap: \"{to}\" belongs to the other side from \"{tag}\"; it fights for its own side."
                            )));
                        }
                    }
                }
                let _ = w;
            }
            if weights.values().all(|w| *w == 0) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.swap: every weight is 0."
                )));
                ok = false;
            }
            if ok {
                out.swap = weights;
            }
        }
    }
    out
}

/// A mod's `[vehicles]` in qm.toml, checked: tags (or all, allied, axis) -> what they become.
pub fn check_vehicles(
    vehicles: &BTreeMap<String, VehicleTweak>,
) -> (
    BTreeMap<String, ResolvedVehicleTweak>,
    Vec<ManifestDiagnostic>,
) {
    let mut diags = Vec::new();
    let mut out = BTreeMap::new();
    for (tag, t) in vehicles {
        let label = format!("vehicles.{tag}");
        if !VEHICLE_GROUPS.contains(&tag.as_str()) && vanilla::vehicle_side(tag).is_none() {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}: \"{tag}\" is not a game vehicle, nor all, allied or axis."
            )));
            continue;
        }
        if let Some(w) = t.weight {
            if VEHICLE_GROUPS.contains(&tag.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.weight: one vehicle at a time, not {tag}."
                )));
            } else if !w.is_finite() || w < 0.0 {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.weight: no less than 0."
                )));
            }
        }
        let mut r = resolve_vehicle_tweak(
            &label,
            tag,
            &t.stats,
            &t.scale,
            t.deflect,
            t.deflect_behind,
            t.damage_from.as_ref(),
            t.swap.as_ref(),
            t.fixed_gun,
            &mut diags,
        );
        // Whether the images are there is the caller's to check, as with overlays.
        r.guns(
            &label,
            t.machine_gun.as_ref(),
            t.main_gun.as_ref(),
            &|_| true,
            &mut diags,
        );
        if let Some(w) = &t.wreck {
            if VEHICLE_GROUPS.contains(&tag.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.wreck: a wreck is one vehicle's; set it on a vehicle's tag, not {tag}."
                )));
            } else if vanilla::wreck_left(tag).is_none() {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{label}.wreck: the game leaves no wreck for {tag}, only debris, so this is never shown."
                )));
            } else if !vanilla::IMAGE_EXTS
                .iter()
                .any(|e| w.to_ascii_lowercase().ends_with(&format!(".{e}")))
            {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.wreck: \"{w}\" is not an image file (png, jpg or bmp)."
                )));
            }
        }
        if let Some(list) = &t.overlays {
            resolve_overlays(&label, list, &mut diags);
        }
        let (fires, _) = check_fires(&label, t.fires.as_deref(), t.muzzle, &mut diags);
        if let Some(list) = &t.turrets {
            resolve_turrets(&label, list, &mut diags);
        }
        if let Some(d) = &t.dismounts {
            check_dismounts(&label, tag, d, &mut diags);
        }
        if r.is_empty()
            && t.weight.is_none()
            && t.call_signs.as_ref().is_none_or(|c| c.is_empty())
            && t.wreck.is_none()
            && t.overlays.is_none()
            && fires.is_none()
            && t.turrets.is_none()
            && t.dismounts.is_none()
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}: sets nothing."
            )));
        }
        out.insert(tag.clone(), r);
    }
    (out, diags)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HooksDef {
    pub lua: String,
}

// ---------------------------------------------------------------------------------------------
// Resolved form handed to the runtime
// ---------------------------------------------------------------------------------------------

/// A unit with variants: the game tags drawn with them (the unit's own, and the units left
/// out that wear its art), its own weight among them and each variant.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedUnitArt {
    pub unit: String,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    pub variants: Vec<ResolvedUnitVariant>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedUnitVariant {
    pub id: String,
    pub weight: f64,
    /// Frame -> image; a frame left out is the unit's own.
    pub frames: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<campaign::ResolvedWhere>,
    /// Frame -> hold point; a frame left out takes the unit's.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hold: BTreeMap<String, ResolvedHold>,
}

/// Frame -> hold point.
pub type Holds = BTreeMap<String, ResolvedHold>;

/// A side's unit art: tag -> frame -> image, the own_size frames, the worn frames with the
/// game frame each was made for, and tag -> hold points.
type UnitArt = (
    BTreeMap<String, BTreeMap<String, String>>,
    BTreeSet<String>,
    BTreeMap<String, String>,
    BTreeMap<String, Holds>,
);

/// A checked faction with every path relative to the mod root (forward slashes) and every
/// string the game shows already worked out.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedFaction {
    /// The file's id: what the entries both sides share are named by (`<id>:<key>`).
    pub id: String,
    /// This side's own id: the faction a profile picks and a save remembers for the side.
    /// The file's `id` unless the side gives its own.
    pub side_id: String,
    pub name: String,
    pub replaces: Side,
    pub side_name: Option<String>,
    pub description: Option<String>,
    /// Vanilla unit tag -> frame -> image.
    pub frames: BTreeMap<String, BTreeMap<String, String>>,
    /// The frames (`<tag>_<frame>`) of units with `own_size`, drawn at their file's size.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub own_size: BTreeSet<String>,
    /// Frames (`<tag>_<frame>`) a unit wears from another (left out, or `copy_from`), with the
    /// frame of that unit they were made for: drawn at that frame's size.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub worn_from: BTreeMap<String, String>,
    /// Units with variants: their looks, by weight.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unit_art: Vec<ResolvedUnitArt>,
    /// Class slot -> frame -> image: the class's look.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub class_looks: BTreeMap<String, BTreeMap<String, String>>,
    /// Class slot -> the unit tags its look is drawn on; a class not here: on every unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub class_look_units: BTreeMap<String, Vec<String>>,
    /// Class slots whose look has `own_size`: its frames are drawn at their files' size.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub class_look_own_size: BTreeSet<String>,
    /// Vanilla unit tag -> frame -> where its launcher is held.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub holds: BTreeMap<String, Holds>,
    /// Class slot -> frame -> where its look's launcher is held.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub class_look_holds: BTreeMap<String, Holds>,
    /// Launcher id (the game's, or `<faction id>:<round>`) -> the launcher as held.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub launchers: BTreeMap<String, ResolvedLauncher>,
    pub weapons: Vec<ResolvedWeapon>,
    pub spawn_swap: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_issue: Option<StandardIssueDef>,
    /// Pool name -> weapons to add and remove.
    pub pools: BTreeMap<String, ResolvedPool>,
    pub classes: BTreeMap<String, ResolvedClass>,
    pub names: Option<ResolvedNames>,
    pub voices: Vec<ResolvedVoiceDir>,
    /// Localisation global -> text. Weapon, class and skill text is folded in here.
    pub text: BTreeMap<String, String>,
    /// Drawn text -> its replacement.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub strings: BTreeMap<String, StringRule>,
    /// `<faction id>:<name>` -> the buff, for `QM.Buffs.define`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub buffs: BTreeMap<String, ResolvedBuff>,
    /// Perk key (a game perk's name, or a new perk's id) -> the perk.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub perks: BTreeMap<String, ResolvedPerk>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vehicle_variants: Vec<ResolvedVehicleVariant>,
    /// Ability key (a game ability's name, or a new one's id) -> the ability.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abilities: BTreeMap<String, ResolvedAbility>,
    /// Condition key (a game condition's name, or a new one's id) -> the condition.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub conditions: BTreeMap<String, ResolvedCondition>,
    /// `[campaign]`, with its image files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<ResolvedCampaign>,
    /// `[[waves]]`: the enemy's soldiers and vehicles, an Axis faction's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waves: Vec<ResolvedWave>,
    /// `[[civilians]]`, their frames as files in the mod folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub civilians: Vec<ResolvedCivilians>,
    /// `[resources]`, checked; `QM.Resources` names each `<faction id>:<key>`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub resources: BTreeMap<String, ResourceDef>,
    /// `[bodies]`, checked, by unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bodies: BTreeMap<String, bodies::BodyDef>,
    /// `[soldiers]`, checked, by unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub soldiers: BTreeMap<String, soldiers::SoldierDef>,
    /// Game global -> image.
    pub sprites: BTreeMap<String, String>,
    /// Game global -> the size it is shown at, handed to the `[sprites]` size rules.
    pub sprite_sizes: BTreeMap<String, ResolvedSpriteSize>,
    /// Game image -> the images a map object drawn with it may have instead.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sprite_variants: BTreeMap<String, ResolvedSpriteVariants>,
    /// Game global -> sound.
    pub sounds: BTreeMap<String, String>,
    /// The faction's sound lines (`[sound_lines]`), files relative to its folder.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sound_lines: BTreeMap<String, crate::sounds::SoundLine>,
    pub vehicles: Vec<ResolvedVehicle>,
    pub explosions: Vec<ResolvedExplosion>,
    pub ordnance: Vec<ResolvedOrdnance>,
    /// The game's grenades the faction reskins (`contact_frag`), already folded into
    /// `sprites` and `text`.
    pub grenade_reskins: Vec<String>,
    pub skills: Vec<ResolvedSkill>,
    pub ranks: Option<ResolvedRanks>,
    pub intro: Option<ResolvedIntro>,
    pub hooks: Option<String>,
}

/// `[intro]`, checked: the date and unit only on the Allied side.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ResolvedIntro {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub lines: Vec<String>,
    /// For the game's 1944 and 1945.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub years: Option<[i64; 2]>,
}

/// One of `size`, `scale` and `like`, and a place, as the size rules of `qm.toml` take them.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ResolvedSpriteSize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_size: Option<[f64; 2]>,
}

/// The `flip` values a sprite rule takes.
pub const SPRITE_FLIPS: [&str; 3] = ["x", "y", "xy"];

/// A `[sprites]` table's size and place, checked: `Some(None)` when it gives neither, `None`
/// (with an error in `diags`) when it is wrong. `has_file`: the entry replaces the image.
pub fn check_sprite_table(
    label: &str,
    global: &str,
    t: &SpriteTable,
    has_file: bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<Option<ResolvedSpriteSize>> {
    let mut error = |m: String| {
        diags.push(ManifestDiagnostic::error(m));
        None
    };
    let set = usize::from(t.size.is_some())
        + usize::from(t.scale.is_some())
        + usize::from(t.like.is_some());
    if set > 1 {
        return error(format!("{label}: give one of size, scale and like."));
    }
    let placed =
        t.offset.is_some() || t.rotate.is_some() || t.flip.is_some() || t.draw_size.is_some();
    if set == 0 && !placed && !has_file && t.variants.is_empty() {
        return error(format!(
            "{label}: needs a file, a size, a place (offset, rotate, flip, draw_size) or variants."
        ));
    }
    let good = |n: f64| n.is_finite() && n > 0.0;
    if t.size.is_some_and(|[w, h]| !good(w) || !good(h))
        || t.scale.is_some_and(|k| !good(k))
        || t.draw_size.is_some_and(|[w, h]| !good(w) || !good(h))
    {
        return error(format!("{label}: sizes and scales must be more than 0."));
    }
    if let Some(like) = &t.like {
        if !is_identifier(like) || like == global {
            return error(format!("{label}: like must name another image."));
        }
    }
    if t.offset
        .is_some_and(|[x, y]| !x.is_finite() || !y.is_finite())
        || t.rotate.is_some_and(|r| !r.is_finite())
    {
        return error(format!("{label}: offset and rotate must be numbers."));
    }
    if let Some(flip) = &t.flip {
        if !SPRITE_FLIPS.contains(&flip.as_str()) {
            return error(format!(
                "{label}: flip is \"x\", \"y\" or \"xy\", not \"{flip}\"."
            ));
        }
    }
    Some((set == 1 || placed).then(|| ResolvedSpriteSize {
        size: t.size,
        scale: t.scale,
        like: t.like.clone(),
        offset: t.offset,
        rotate: t.rotate,
        flip: t.flip.clone(),
        draw_size: t.draw_size,
    }))
}

/// Whether a `[sprites]` name is a building's: the game draws it as `<name>_floor` and
/// `<name>_roof`, and has no image of the name itself.
pub fn is_building_image(name: &str) -> bool {
    !vanilla::is_image(name) && vanilla::is_image(&format!("{name}_floor"))
}

/// A `[sprites]` entry's `variants` and `weight`, checked: false (with errors in `diags`) when
/// one is wrong. A building's variant takes `floor` and `roof`, any other's `file`.
pub fn check_sprite_variants(
    label: &str,
    global: &str,
    variants: &[SpriteVariant],
    weight: Option<f64>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let mut errs: Vec<String> = Vec::new();
    let mut where_ok = true;
    let mut error = |m: String| errs.push(m);
    let fair = |w: f64| w.is_finite() && w >= 0.0;
    if weight.is_some_and(|w| !fair(w)) {
        error(format!("{label}.weight: a number, 0 or more."));
    }
    if weight.is_some() && variants.is_empty() {
        error(format!(
            "{label}.weight: the game's image's chance against variants, which it has none of."
        ));
    }
    let building = is_building_image(global);
    for (i, v) in variants.iter().enumerate() {
        let at = format!("{label}.variants[{i}]");
        if building {
            if v.file.is_some() {
                error(format!("{at}: {global} is a building, drawn as its floor and roof: give floor and roof in place of file."));
            } else if v.floor.is_none() && v.roof.is_none() {
                error(format!("{at}: needs floor or roof (or both)."));
            }
        } else {
            if v.floor.is_some() || v.roof.is_some() {
                error(format!(
                    "{at}: floor and roof are a building's; {global} takes file."
                ));
            }
            if v.file.is_none() {
                error(format!("{at}: needs a file."));
            }
        }
        if v.weight.is_some_and(|w| !fair(w)) {
            error(format!("{at}.weight: a number, 0 or more."));
        }
        if let Some(w) = &v.r#where {
            if campaign::resolve_where(&format!("{at}.where"), w, diags).is_none() {
                where_ok = false;
            }
        }
    }
    let ok = errs.is_empty() && where_ok;
    diags.extend(errs.into_iter().map(ManifestDiagnostic::error));
    ok
}

/// A `[sprites]` entry's variants, their files made relative to the mod folder.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ResolvedSpriteVariants {
    /// The game's own image's chance (0 unless set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    pub list: Vec<ResolvedSpriteVariant>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ResolvedSpriteVariant {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roof: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destroyed: Option<String>,
    pub weight: f64,
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub r#where: Option<ResolvedWhere>,
}

/// Rank names. A list holds ranks 0 to 3; a missing one keeps the game's.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ResolvedRanks {
    pub soldier: Vec<String>,
    pub officer: Vec<String>,
    pub recruit: Option<String>,
    pub cadet: Option<String>,
    pub sarge: Option<String>,
    /// Skill gained at promotion to rank 1, 2, 3; a missing one keeps the game's.
    pub promotion_skill: Vec<i64>,
}

/// A class skill for `QM.Skills.set`.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSkill {
    pub class: String,
    pub slot: u32,
    pub name: Option<String>,
    pub description: Option<String>,
    /// The icon, relative to the mod folder.
    pub icon: Option<String>,
    pub cooldown: Option<f64>,
    pub unlock: Option<u32>,
    pub game_class: Option<String>,
    pub game_slot: Option<u32>,
    /// `<faction id>:<id>`.
    pub ordnance: Option<String>,
    pub remove: bool,
    pub backdrop: bool,
    pub sprite_icon: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff_targets: Option<String>,
    /// Resource -> amount, the faction's own as `<faction id>:<key>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<BTreeMap<String, f64>>,
}

/// An explosion for `QM.Explosions.register`: its id is `<faction id>:<id>`; the numbers use
/// the game's names (`fragRadius`).
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedExplosion {
    pub id: String,
    /// The game's tag of the one it changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    pub based_on: String,
    pub numbers: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub impact: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub solid_shot: bool,
}

/// The kinds of `[[ordnance]]`: (kind, the game's explosion when left out; none for a drop).
pub const ORDNANCE_KINDS: &[(&str, &str)] = &[
    ("thrown", "frag"),
    ("rifle", "rifle_grenade"),
    ("launcher", "faust"),
    ("mortar", "mortar"),
    ("artillery", "artillery"),
    ("airstrike", "bomb"),
    ("drop", ""),
    ("loiter", "frag"),
    ("lands", "bomb"),
];

/// The keys that make ordnance stand in for the game's own: (key, its kind, what it replaces).
/// A side, or both: `"allied"`, `"axis"` or `"both"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SideWord {
    Allied,
    Axis,
    Both,
}

impl SideWord {
    pub fn sides(self) -> Vec<Side> {
        match self {
            SideWord::Allied => vec![Side::Allied],
            SideWord::Axis => vec![Side::Axis],
            SideWord::Both => vec![Side::Allied, Side::Axis],
        }
    }
}

/// `replaces` on an `[[ordnance]]` entry: a name, a list, or a table of name = side.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Replaces {
    One(String),
    Many(Vec<String>),
    PerSide(BTreeMap<String, SideWord>),
}

/// Sides as the runtime takes them: `"allied"`, `"axis"` or `"both"`.
pub fn side_word(sides: &[Side]) -> Option<String> {
    match (sides.contains(&Side::Allied), sides.contains(&Side::Axis)) {
        (true, true) => Some("both".into()),
        (true, false) => Some("allied".into()),
        (false, true) => Some("axis".into()),
        (false, false) => None,
    }
}

/// The `[[ordnance]]` keys from before `replaces` (2.2.0), with the name each one is.
pub const OLD_REPLACES_KEYS: &[(&str, &str)] = &[
    ("replaces_frag", "frag"),
    ("replaces_rifle_grenade", "rifle_grenade"),
    ("replaces_mortar", "mortar"),
    ("replaces_artillery", "artillery"),
    ("replaces_bombing", "bombing"),
    ("replaces_strafing", "strafing"),
    ("replaces_drop", "supply_drop"),
];

/// Ordnance for `QM.Ordnance.register`.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedOrdnance {
    /// `<faction id>:<id>`.
    pub id: String,
    /// `"thrown"`, `"rifle"`, `"launcher"`, `"mortar"`, `"artillery"`, `"airstrike"`, `"drop"`,
    /// `"loiter"` or `"lands"`.
    pub kind: String,
    /// Shown on a fourth skill's button.
    pub name: Option<String>,
    pub description: Option<String>,
    /// The image, relative to the mod folder (none for a mortar or artillery without one).
    pub sprite: Option<String>,
    /// A faction explosion's full id, or a game explosion tag.
    pub explosion: String,
    pub range: Option<f64>,
    pub cooldown: Option<f64>,
    pub tension: Option<f64>,
    /// A thrown grenade's turn rate in the air; 0 points it the way it was thrown.
    pub spin: Option<f64>,
    /// A thrown grenade that goes off where it lands.
    pub impact: bool,
    pub skill_class: Option<String>,
    pub skill_slot: Option<u32>,
    pub skill_unlock: Option<u32>,
    pub skill_icon: Option<String>,
    pub skill_backdrop: bool,
    pub skill_sprite_icon: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// A launcher's pose: the soldier's `<pose>_bazooka` and `<pose>_bazookaFired` frames.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose: Option<String>,
    /// What of the game's it stands in for, by name, and for whom: `"allied"`, `"axis"` or
    /// `"both"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub replaces: BTreeMap<String, String>,
    pub shots: Option<u32>,
    pub spread: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    /// The plane's image, relative to the mod folder.
    pub plane: Option<String>,
    pub contents: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall_immune: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall_pass: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall_pass_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scatter: Option<Scatter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle_damage: Option<BTreeMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guided: Option<ResolvedGuided>,
    /// A drone's own keys.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub drone: Option<ResolvedDrone>,
    /// An aircraft's own keys.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub aircraft: Option<ResolvedAircraft>,
}

/// How far off a throw lands, as a share of its distance (the game's skill throw: 0.125): one
/// share, or `[with no experience, with 100]`, between the two by the thrower's experience.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Scatter {
    Share(f64),
    ByExperience([f64; 2]),
}

impl Scatter {
    pub fn shares(self) -> (f64, f64) {
        match self {
            Scatter::Share(s) => (s, s),
            Scatter::ByExperience([a, b]) => (a, b),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedWeapon {
    pub tag: String,
    /// Its title, in place of the game's for the tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `"reskin"` or `"new"`.
    pub mode: String,
    pub based_on: Option<String>,
    pub top: Option<String>,
    pub side: Option<String>,
    pub sounds: Vec<String>,
    /// A game sound global used instead of the faction's own files.
    pub sound_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_most: Option<i64>,
    pub mag_name: Option<String>,
    pub mag_file: Option<String>,
    pub stats: WeaponStats,
    /// The kind it uses, already folded into `behaviour`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub behaviour: WeaponBehaviour,
    /// The game AT rifle whose pick-up gives this weapon to the faction's soldiers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces_pickup: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ResolvedPool {
    pub add: Vec<String>,
    pub remove: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub weights: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedClass {
    pub start_weapon: Option<String>,
    pub unlocks: Option<Vec<String>>,
    pub bonus: Option<ClassBonus>,
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedNamePool {
    pub first: Vec<String>,
    pub last: Vec<String>,
    pub format: NameFormat,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedNames {
    pub soldiers: Option<ResolvedNamePool>,
    pub french: Option<ResolvedNamePool>,
    pub vehicles: Vec<String>,
    /// `units` but `french` (which is `french` above): `grunt`, `para`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub units: BTreeMap<String, ResolvedNamePool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedVoiceDir {
    /// Vanilla folder, e.g. `sounds/vo/allied`.
    pub vanilla_dir: String,
    pub fill_missing: bool,
    /// Vanilla file stem (`contact3`) -> faction file.
    pub exact: BTreeMap<String, String>,
    /// Vanilla stem prefix (`contact`) -> the faction's numbered files in order.
    pub pools: BTreeMap<String, Vec<String>>,
    /// What the runtime hands to QM.Sounds: a sound line for each of the game's voice lines
    /// or sets in the folder the faction has recordings for.
    pub lines: Vec<ResolvedVoiceLine>,
}

/// One of a faction's `[voices]` as a sound line: the game's voice line or numbered set it
/// replaces, and the faction's recordings each play picks from.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedVoiceLine {
    /// The game's sound: a single line (`newGuy`), a numbered set (`enemyFJ`), or with
    /// `fill_missing = false` one number of a set (`contact3`).
    pub name: String,
    /// Its game file's name; a set's, the part before the number (`fs_`): what a choice that
    /// gives one of its files to another source names.
    pub file: String,
    /// A set's numbers; 0 for one sound.
    pub count: u32,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedVehicle {
    pub tag: String,
    pub name: Option<String>,
    /// Game global (`shermanBody`) -> image.
    pub parts: BTreeMap<String, String>,
    /// Debris images in order; the runtime spreads them over the vanilla debris frames.
    pub debris: Vec<String>,
    /// Call signs given to this vehicle when it spawns.
    pub call_signs: Vec<String>,
    /// The vanilla function that spawns it (`spawnSherman`), when call signs are set.
    pub spawner: Option<String>,
    /// Its numbers, deflection and swap.
    #[serde(flatten)]
    pub tweak: ResolvedVehicleTweak,
    /// With variants: how often it spawns as itself among them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Its overlays, files relative to the faction's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Vec<ResolvedOverlay>>,
    /// The ordnance its main gun's shots leave as: the faction's under its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muzzle: Option<[f64; 2]>,
    /// Its turrets, parents first, files relative to the faction's folder and a gun's fires
    /// resolved; `Some([])` takes its vehicle's away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turrets: Option<Vec<TurretDef>>,
    /// Soldiers who ride in it and get out at the front.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dismounts: Option<ResolvedDismounts>,
}

/// Result of reading one mod's `faction.toml`.
#[derive(Debug, Clone)]
pub struct FactionReport {
    /// `None` when the file has errors; the faction is then not loaded.
    pub faction: Option<ResolvedFaction>,
    /// The file's other half (`[allied]` or `[axis]`), when it has one. `None` with errors too.
    pub other: Option<ResolvedFaction>,
    pub diagnostics: Vec<ManifestDiagnostic>,
}

impl FactionReport {
    /// The faction's halves: the side it `replaces`, then the other one if any.
    pub fn halves(&self) -> impl Iterator<Item = &ResolvedFaction> {
        self.faction.iter().chain(self.other.iter())
    }
}

impl FactionReport {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error)
    }
}

/// True when the mod folder has a `faction.toml`.
pub fn has_faction_file(mod_dir: &Path) -> bool {
    mod_dir.join(FACTION_FILE).is_file()
}

/// Who a faction mod is, without checking its files: enough for a mod list.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactionHeader {
    pub id: String,
    pub name: String,
    pub replaces: Side,
    /// The other side, when the file holds it too (an `[allied]` or `[axis]` half).
    pub other: Option<Side>,
}

/// Reads the header of `<mod_dir>/faction.toml`, or `None` if there is none or it doesn't parse.
pub fn read_faction_header(mod_dir: &Path) -> Option<FactionHeader> {
    #[derive(Deserialize)]
    struct Head {
        id: String,
        name: String,
        replaces: Side,
    }
    let text = fs::read_to_string(mod_dir.join(FACTION_FILE)).ok()?;
    let table: toml::Table = toml::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let table = match blocks_as_halves(&table) {
        Ok(Some(t)) => t,
        Ok(None) => table,
        Err(_) => return None,
    };
    let halves: Vec<Side> = [Side::Allied, Side::Axis]
        .into_iter()
        .filter(|s| table.get(s.as_str()).is_some_and(|v| v.is_table()))
        .collect();
    let head: Head = toml::Value::Table(table).try_into().ok()?;
    let other = head.replaces.other();
    let has_other = halves.contains(&other);
    Some(FactionHeader {
        id: head.id,
        name: head.name,
        replaces: head.replaces,
        other: has_other.then_some(other),
    })
}

/// Reads `<mod_dir>/faction.toml` and checks it against the files in `mod_dir`.
pub fn load_faction(mod_dir: &Path) -> FactionReport {
    let path = mod_dir.join(FACTION_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => check_faction(&text, mod_dir),
        Err(e) => FactionReport {
            faction: None,
            other: None,
            diagnostics: vec![ManifestDiagnostic::error(format!(
                "{FACTION_FILE}: can't read the file ({e})."
            ))],
        },
    }
}

/// The keys of a `[[faction]]` block that say which side it is and who.
pub const BLOCK_HEADER_KEYS: &[&str] = &["id", "name", "replaces", "side_name", "description"];

/// The keys that belong to one side (a `[[faction]]` block, or the older `[allied]`/`[axis]`
/// half): its people and vehicles.
pub const SIDE_KEYS: &[&str] = &[
    "units",
    "spawn_swap",
    "classes",
    "names",
    "voices",
    "vehicles",
    "vehicle_variants",
    "skills",
    "ranks",
    "intro",
];

/// Keys the file holds once for both sides, which a block may hold too: moved to the top level.
const BLOCK_ONCE_KEYS: &[&str] = &["campaign", "waves", "civilians", "standard_issue"];

/// A file written as `[[faction]]` blocks (one per side it replaces, the shared keys at the
/// top level), as the older layout reads: the first block's keys at the top level, the second
/// block as that side's `[allied]` or `[axis]` half. `Ok(None)` when the file has no blocks;
/// `Err` with what is wrong with them.
pub fn blocks_as_halves(table: &toml::Table) -> Result<Option<toml::Table>, Vec<String>> {
    let Some(blocks) = table.get("faction") else {
        return Ok(None);
    };
    let mut errors = Vec::new();
    let Some(blocks) = blocks
        .as_array()
        .filter(|a| a.iter().all(toml::Value::is_table))
    else {
        return Err(vec![
            "faction: write each side as a [[faction]] block, with double brackets.".into(),
        ]);
    };
    for half in ["allied", "axis"] {
        if table.contains_key(half) {
            errors.push(format!(
                "[{half}]: with [[faction]] blocks, that side is a [[faction]] block of its own (replaces = \"{half}\")."
            ));
        }
    }
    for k in table.keys() {
        if BLOCK_HEADER_KEYS.contains(&k.as_str()) || SIDE_KEYS.contains(&k.as_str()) {
            errors.push(format!(
                "{k}: with [[faction]] blocks, {k} is one side's; put it in that side's block (faction.{k})."
            ));
        }
    }
    if blocks.is_empty() || blocks.len() > 2 {
        errors.push(format!(
            "faction: {} [[faction]] blocks; a file has one for each side it replaces, one or two.",
            blocks.len()
        ));
    }
    let mut out = table.clone();
    out.remove("faction");
    let mut sides: Vec<String> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let Some(b) = b.as_table() else { continue };
        let side = b
            .get("replaces")
            .and_then(toml::Value::as_str)
            .unwrap_or("");
        let at = format!(
            "[[faction]] block {} ({})",
            i + 1,
            if side.is_empty() { "no side" } else { side }
        );
        if side != "allied" && side != "axis" {
            errors.push(format!("{at}: replaces is \"allied\" or \"axis\"."));
        } else if sides.iter().any(|s| s == side) {
            errors.push(format!("{at}: two blocks replace the {side} side."));
        }
        sides.push(side.to_string());
        let mut half = toml::Table::new();
        for (k, v) in b {
            let key = k.as_str();
            if BLOCK_ONCE_KEYS.contains(&key) {
                if out.contains_key(key) {
                    errors.push(format!("{at}: {key} is given twice; the file holds one."));
                } else {
                    out.insert(k.clone(), v.clone());
                }
            } else if BLOCK_HEADER_KEYS.contains(&key) || SIDE_KEYS.contains(&key) {
                if i == 0 {
                    out.insert(k.clone(), v.clone());
                } else if key != "replaces" {
                    half.insert(k.clone(), v.clone());
                }
            } else if SHARED_KEYS.contains(&key) {
                errors.push(format!(
                    "{at}: {key} is shared by both sides; put it at the top level, above the first [[faction]] block."
                ));
            } else {
                errors.push(format!("{at}: {key} is not a key of a [[faction]] block."));
            }
        }
        if i == 1 {
            out.insert(side.to_string(), toml::Value::Table(half));
        }
    }
    if errors.is_empty() {
        Ok(Some(out))
    } else {
        Err(errors)
    }
}

/// Checks `faction.toml` text against the files under `mod_dir`.
/// `[pools]` in a mod's `qm.toml`: a faction's pool checks, with the game's weapons as the known
/// ones (a weapon another mod makes is a warning, not an error).
pub fn check_pools(
    pools: &BTreeMap<String, PoolEdit>,
) -> (BTreeMap<String, ResolvedPool>, Vec<ManifestDiagnostic>) {
    let root = Path::new(".");
    let mut cx = Checker {
        root,
        diags: Vec::new(),
        held: Vec::new(),
        prefix: String::new(),
        mute: false,
        in_half: false,
        fid: String::new(),
        buff_names: BTreeSet::new(),
        inline_buffs: BTreeMap::new(),
        variant_ids: BTreeSet::new(),
        poses: BTreeSet::new(),
        weapon_poses: BTreeSet::new(),
    };
    let known: BTreeSet<String> = vanilla::WEAPONS
        .iter()
        .map(|(t, _)| t.to_string())
        .collect();
    let out = cx.pool_table(pools, &known, false);
    (out, cx.diags)
}

pub fn check_faction(text: &str, mod_dir: &Path) -> FactionReport {
    let text = text.trim_start_matches('\u{feff}');
    let fail = |diagnostics| FactionReport {
        faction: None,
        other: None,
        diagnostics,
    };
    // `[[faction]]` blocks are read as the older layout: the first block at the top level, the
    // second as the other side's half.
    let blocks = match toml::from_str::<toml::Table>(text).map(|t| blocks_as_halves(&t)) {
        Ok(Err(errors)) => {
            return fail(
                errors
                    .into_iter()
                    .map(|e| ManifestDiagnostic::error(format!("{FACTION_FILE}: {e}")))
                    .collect(),
            )
        }
        Ok(Ok(Some(t))) => Some(t),
        _ => None,
    };
    let parsed = match blocks {
        Some(t) => toml::Value::Table(t).try_into::<FactionFile>(),
        None => toml::from_str(text),
    };
    let file: FactionFile = match parsed {
        Ok(f) => f,
        Err(e) => {
            // A key that is the whole faction's, put inside a half: say where it goes.
            let misplaced = misplaced_shared_keys(text);
            if !misplaced.is_empty() {
                return fail(misplaced);
            }
            return fail(vec![ManifestDiagnostic::error(format!(
                "{FACTION_FILE}: {}",
                e.to_string().trim_end()
            ))]);
        }
    };
    let mut cx = Checker {
        root: mod_dir,
        diags: Vec::new(),
        held: Vec::new(),
        prefix: String::new(),
        mute: false,
        in_half: false,
        fid: String::new(),
        buff_names: BTreeSet::new(),
        inline_buffs: BTreeMap::new(),
        variant_ids: BTreeSet::new(),
        poses: BTreeSet::new(),
        weapon_poses: BTreeSet::new(),
    };
    let (faction, other) = cx.resolve_file(&file);
    let report = FactionReport {
        faction,
        other,
        diagnostics: cx.diags,
    };
    if report.has_errors() {
        FactionReport {
            faction: None,
            other: None,
            ..report
        }
    } else {
        report
    }
}

/// A mod's `qm.toml` `[[explosions]]` and `[[ordnance]]`, checked and compiled as a faction's
/// are: ids become `<mod id>:<id>`, files are relative to the mod folder, and `replaces` with
/// no `sides` stands in for both sides. A reskin of one of the game's grenades is a faction's;
/// in `qm.toml` its images and text are replaced as files and `[strings]`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ModOrdnance {
    pub explosions: Vec<ResolvedExplosion>,
    pub ordnance: Vec<ResolvedOrdnance>,
}

/// A mod's own variants of the game's vehicles from `qm.toml` (`[[vehicle_variants]]`), checked
/// and compiled as a faction's are, for both sides. `ordnance` and `explosions`: the file's own,
/// which a variant's `fires` can name.
pub fn check_mod_variants(
    mod_id: &str,
    mod_dir: &Path,
    variants: &toml::Value,
    ordnance: Option<&toml::Value>,
    explosions: Option<&toml::Value>,
) -> (Vec<ResolvedVehicleVariant>, Vec<ManifestDiagnostic>) {
    let mut table = toml::Table::new();
    table.insert("schema".into(), toml::Value::Integer(1));
    table.insert("id".into(), toml::Value::String(mod_id.to_string()));
    table.insert("name".into(), toml::Value::String(mod_id.to_string()));
    table.insert("replaces".into(), toml::Value::String("allied".into()));
    table.insert("vehicle_variants".into(), variants.clone());
    for (key, value) in [("explosions", explosions), ("ordnance", ordnance)] {
        if let Some(v) = value {
            table.insert(key.into(), v.clone());
        }
    }
    let file: FactionFile = match toml::Value::Table(table).try_into() {
        Ok(f) => f,
        Err(e) => {
            return (
                Vec::new(),
                vec![ManifestDiagnostic::error(format!(
                    "qm.toml [[vehicle_variants]]: {}",
                    e.to_string().trim_end()
                ))],
            )
        }
    };
    let mut cx = Checker::for_mod(mod_id, mod_dir);
    let variants = cx.variants_of(&file, None);
    let diags: Vec<ManifestDiagnostic> = cx
        .diags
        .into_iter()
        .map(|d| ManifestDiagnostic {
            message: match d.message.strip_prefix(&format!("{FACTION_FILE}: ")) {
                Some(rest) => format!("qm.toml: {rest}"),
                None => d.message.clone(),
            },
            ..d
        })
        .collect();
    (variants, diags)
}

/// An `icon` that names a file (relative to the mod folder) rather than an image in the game:
/// a path, or an image file's name. `qm.toml`'s perks, abilities and conditions take both.
pub fn icon_is_file(icon: &str) -> bool {
    let lower = icon.to_ascii_lowercase();
    icon.contains('/')
        || icon.contains('\\')
        || [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e))
}

/// Checks a mod's `qm.toml` `[[explosions]]` and `[[ordnance]]` (each `None` when the file has
/// none). Messages name `qm.toml`; with any error, nothing is returned.
pub fn check_mod_ordnance(
    mod_id: &str,
    mod_dir: &Path,
    explosions: Option<&toml::Value>,
    ordnance: Option<&toml::Value>,
) -> (Option<ModOrdnance>, Vec<ManifestDiagnostic>) {
    let to_qm = |d: ManifestDiagnostic| ManifestDiagnostic {
        message: match d.message.strip_prefix(&format!("{FACTION_FILE}: ")) {
            Some(rest) => format!("qm.toml: {rest}"),
            None => d.message.clone(),
        },
        ..d
    };
    let mut table = toml::Table::new();
    table.insert("schema".into(), toml::Value::Integer(1));
    table.insert("id".into(), toml::Value::String(mod_id.to_string()));
    table.insert("name".into(), toml::Value::String(mod_id.to_string()));
    table.insert("replaces".into(), toml::Value::String("allied".into()));
    for (key, value) in [("explosions", explosions), ("ordnance", ordnance)] {
        if let Some(v) = value {
            table.insert(key.into(), v.clone());
        }
    }
    let file: FactionFile = match toml::Value::Table(table).try_into() {
        Ok(f) => f,
        Err(e) => {
            return (
                None,
                vec![ManifestDiagnostic::error(format!(
                    "qm.toml [[ordnance]] / [[explosions]]: {}",
                    e.to_string().trim_end()
                ))],
            )
        }
    };
    let mut cx = Checker::for_mod(mod_id, mod_dir);
    for (i, g) in file.ordnance.iter().enumerate() {
        if let Some(r) = &g.reskin {
            cx.error(format!(
                "ordnance[{i}]: reskin = \"{r}\" is for a faction. In qm.toml, change a game grenade's look with image files in assets/ and its text with [strings]."
            ));
        }
    }
    let explosions = cx.explosions(&file);
    let ordnance = cx.ordnance(&file, &explosions);
    let diags: Vec<ManifestDiagnostic> = cx.diags.into_iter().map(to_qm).collect();
    if diags
        .iter()
        .any(|d| matches!(d.severity, DiagnosticSeverity::Error))
    {
        return (None, diags);
    }
    (
        Some(ModOrdnance {
            explosions,
            ordnance,
        }),
        diags,
    )
}

/// A mod's own weapon from `qm.toml` (`[[weapons]]`), as `QM.Weapons.load` takes it: every file
/// by its full path.
#[derive(Debug, Clone, Serialize)]
pub struct ModWeapon {
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side_file: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sound_files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_most: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mag_file: Option<String>,
    pub stats: WeaponStats,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<String>,
    /// Its behaviour, as `QM.Weapons.set` takes it.
    pub behaviour: serde_json::Value,
}

/// Checks a mod's `qm.toml` `[[weapons]]` with its `[weapon_kinds]`, as a faction's: `tables` are
/// the mod's (its `[buffs]`, `[[ordnance]]` and `[[explosions]]` are what weapons may name; costs are checked with the file's others). Messages name `qm.toml`; with any error, nothing is returned.
pub fn check_mod_weapons(
    mod_id: &str,
    mod_dir: &Path,
    tables: &toml::Table,
) -> (Option<Vec<ModWeapon>>, Vec<ManifestDiagnostic>) {
    let mut table = toml::Table::new();
    table.insert("schema".into(), toml::Value::Integer(1));
    table.insert("id".into(), toml::Value::String(mod_id.to_string()));
    table.insert("name".into(), toml::Value::String(mod_id.to_string()));
    table.insert("replaces".into(), toml::Value::String("allied".into()));
    for key in ["weapons", "weapon_kinds"] {
        if let Some(v) = tables.get(key) {
            table.insert(key.into(), v.clone());
        }
    }
    let mut file: FactionFile = match toml::Value::Table(table).try_into() {
        Ok(f) => f,
        Err(e) => {
            return (
                None,
                vec![ManifestDiagnostic::error(format!(
                    "qm.toml [[weapons]] / [weapon_kinds]: {}",
                    e.to_string().trim_end()
                ))],
            )
        }
    };
    // The tables weapons may name are checked where they are written: what can't be read there is
    // left out here.
    fn named<T: serde::de::DeserializeOwned>(tables: &toml::Table, key: &str) -> Option<T> {
        tables.get(key).cloned()?.try_into().ok()
    }
    file.buffs = named(tables, "buffs").unwrap_or_default();
    file.ordnance = named(tables, "ordnance").unwrap_or_default();
    file.explosions = named(tables, "explosions").unwrap_or_default();
    let mut cx = Checker {
        root: mod_dir,
        diags: Vec::new(),
        held: vec![Side::Allied, Side::Axis],
        prefix: String::new(),
        mute: false,
        in_half: false,
        fid: mod_id.to_string(),
        buff_names: file.buffs.keys().cloned().collect(),
        inline_buffs: BTreeMap::new(),
        variant_ids: BTreeSet::new(),
        poses: BTreeSet::new(),
        weapon_poses: BTreeSet::new(),
    };
    for (i, w) in file.weapons.iter().enumerate() {
        if w.replaces_pickup.is_some() {
            cx.error(format!(
                "weapons[{i}]: replaces_pickup is for a faction's soldiers; in qm.toml, change the pick-up with reskin."
            ));
        }
    }
    let mut out = Vec::new();
    for (w, text, pools) in cx.weapons(&file) {
        let full = |rel: &String| mod_dir.join(rel).to_string_lossy().replace('\\', "/");
        let mut behaviour = serde_json::to_value(&w.behaviour).unwrap_or_default();
        for key in ["tracer", "casing"] {
            if let Some(look) = behaviour.get_mut(key).and_then(|l| l.as_object_mut()) {
                if let Some(rel) = look
                    .remove("image")
                    .and_then(|i| i.as_str().map(String::from))
                {
                    look.insert("image_file".into(), full(&rel).into());
                }
            }
        }
        // A buff written in place goes along as it is; one of the mod's by its full name.
        if let Some(BuffRef::Name(name)) = &w.behaviour.buff {
            if let Some(own) = cx.inline_buffs.get(name) {
                behaviour["buff"] = serde_json::to_value(own).unwrap_or_default();
            }
        }
        out.push(ModWeapon {
            top_file: w.top.as_ref().map(full),
            side_file: w.side.as_ref().map(full),
            sound_files: w.sounds.iter().map(full).collect(),
            sound: w.sound_name,
            sound_most: w.sound_most,
            mag: w.mag_name,
            mag_file: w.mag_file.as_ref().map(full),
            tag: w.tag,
            based_on: w.based_on,
            description: text,
            stats: w.stats,
            pools,
            behaviour,
        });
    }
    let diags: Vec<ManifestDiagnostic> = cx
        .diags
        .into_iter()
        .map(|d| ManifestDiagnostic {
            message: d
                .message
                .replace(&format!("{FACTION_FILE}: "), "qm.toml: ")
                .replace("in this faction", "in the mod's qm.toml")
                .replace("of this faction", "of this mod"),
            ..d
        })
        .collect();
    let bad = diags
        .iter()
        .any(|d| matches!(d.severity, DiagnosticSeverity::Error));
    ((!bad).then_some(out), diags)
}

/// `[allied]` or `[axis]` keys that belong at the top level, as errors.
fn misplaced_shared_keys(text: &str) -> Vec<ManifestDiagnostic> {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for half in ["allied", "axis"] {
        if let Some(toml::Value::Table(t)) = table.get(half) {
            for k in SHARED_KEYS {
                if t.contains_key(*k) {
                    out.push(ManifestDiagnostic::error(format!(
                        "{FACTION_FILE}: {half}.{k}: {k} is the whole faction's, shared by both sides; put it at the top level, not inside [{half}]."
                    )));
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------------------------

struct Checker<'a> {
    root: &'a Path,
    diags: Vec<ManifestDiagnostic>,
    /// The sides the file holds: its `replaces` side, and the side of its other half.
    held: Vec<Side>,
    /// Put before each message: `axis.` while the other half is checked.
    prefix: String,
    /// While checking the other half's copy of the shared sections: their messages were given
    /// already.
    mute: bool,
    /// The other half is being checked.
    in_half: bool,
    /// The faction's id and its `[buffs]` names, for the buffs weapons, skills and classes
    /// name; buffs defined in place (a table) are collected here.
    fid: String,
    buff_names: BTreeSet<String>,
    inline_buffs: BTreeMap<String, ResolvedBuff>,
    /// The ids of the file's vehicle variants (both halves), which vehicle_damage may name.
    variant_ids: BTreeSet<String>,
    /// The poses of the file's launchers: `<pose>_bazooka` and `<pose>_bazookaFired` are frames
    /// a unit, variant or class look may have.
    poses: BTreeSet<String>,
    /// The poses of the file's weapons: `<pose>_<frame>` for any of the unit's frames.
    weapon_poses: BTreeSet<String>,
}

/// An id inside the faction: lowercase letters, digits and underscores.
fn is_local_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `fragRadius` as written in faction.toml: `frag_radius`.
fn snake(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether a sound file under dir makes a sound of this name: `name.wav`, or a set's `name1.wav`.
fn has_sound_asset(dir: &Path, name: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            return has_sound_asset(&path, name);
        }
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
        let stem = path.file_stem().and_then(|x| x.to_str()).unwrap_or("");
        vanilla::AUDIO_EXTS
            .iter()
            .any(|a| a.eq_ignore_ascii_case(ext))
            && (stem.eq_ignore_ascii_case(name)
                || stem
                    .trim_end_matches(|c: char| c.is_ascii_digit())
                    .trim_end_matches('_')
                    .eq_ignore_ascii_case(name))
    })
}

pub fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A `not_with` name that is none of the game's conditions, the same file's or a full id: a
/// warning, and it never matches.
fn not_with_name(
    label: &str,
    name: &str,
    own: &BTreeMap<String, ConditionDef>,
) -> Option<ManifestDiagnostic> {
    if vanilla::game_condition(name).is_some() || own.contains_key(name) {
        return None;
    }
    if let Some((m, k)) = name.split_once(':') {
        if !m.is_empty() && is_tag(k) {
            return None;
        }
    }
    Some(ManifestDiagnostic::warning(format!(
        "{label}.not_with: \"{name}\" is none of the game's conditions or this file's; another mod's is written <mod id>:<key>."
    )))
}

/// A `not_with` name as the runtime takes it: the game's by name, the faction's own by full id.
fn not_with_full(faction: &str, name: &str) -> String {
    if vanilla::game_condition(name).is_some() || name.contains(':') {
        name.to_string()
    } else {
        format!("{faction}:{name}")
    }
}

fn is_tag(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A launcher's pose: one word of letters and digits (its frames are `<pose>_bazooka`).
pub fn is_pose_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The game frames a launcher's pose has its own of.
pub const POSE_FRAMES: &[&str] = &["bazooka", "bazookaFired"];

/// Splits `contact12` into `("contact", 12)`.
/// A voice folder's recordings as sound lines, by the game's file names (any letter case):
/// each of the game's sets in `game_dir` the folder has numbered recordings for, all of them
/// picked from (with `fill`; else each recording for its own number), and each single line
/// with a recording of its name (with `fill`, else of its set's).
fn voice_lines(
    game_dir: &str,
    fill: bool,
    exact: &BTreeMap<String, String>,
    pools: &BTreeMap<String, Vec<String>>,
) -> Vec<ResolvedVoiceLine> {
    let exact_lc: BTreeMap<String, &String> = exact
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    let mut pools_lc: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, v) in pools {
        pools_lc
            .entry(k.to_ascii_lowercase())
            .or_default()
            .extend(v.iter().cloned());
    }
    pools_lc.retain(|_, v| !v.is_empty());
    let mut out = Vec::new();
    for s in vanilla::game_sounds()
        .iter()
        .filter(|s| s.folder == game_dir)
    {
        let file = s.file.to_ascii_lowercase();
        if s.pool {
            if fill {
                if let Some(pool) = pools_lc.get(&file) {
                    out.push(ResolvedVoiceLine {
                        name: s.name.to_string(),
                        file: s.file.to_string(),
                        count: s.files,
                        files: pool.clone(),
                    });
                }
            } else {
                for n in 1..=s.files {
                    if let Some(f) = exact_lc.get(&format!("{file}{n}")) {
                        out.push(ResolvedVoiceLine {
                            name: format!("{}{n}", s.name),
                            file: format!("{}{n}", s.file),
                            count: 0,
                            files: vec![(*f).clone()],
                        });
                    }
                }
            }
            continue;
        }
        let files = match exact_lc.get(&file) {
            Some(f) => vec![(*f).clone()],
            None if fill => match split_number(&file).and_then(|(p, _)| pools_lc.get(p)) {
                Some(pool) => pool.clone(),
                None => continue,
            },
            None => continue,
        };
        out.push(ResolvedVoiceLine {
            name: s.name.to_string(),
            file: s.file.to_string(),
            count: 0,
            files,
        });
    }
    out
}

fn split_number(stem: &str) -> Option<(&str, u32)> {
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || digits == stem.len() {
        return None;
    }
    let (prefix, num) = stem.split_at(stem.len() - digits);
    num.parse().ok().map(|n| (prefix, n))
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

impl<'a> Checker<'a> {
    /// For an ordinary mod's tables, which are no faction's: a `replaces` with no `sides` is for
    /// both sides.
    fn for_mod(mod_id: &str, mod_dir: &'a Path) -> Self {
        Checker {
            root: mod_dir,
            diags: Vec::new(),
            held: vec![Side::Allied, Side::Axis],
            prefix: String::new(),
            mute: false,
            in_half: false,
            fid: mod_id.to_string(),
            buff_names: BTreeSet::new(),
            inline_buffs: BTreeMap::new(),
            variant_ids: BTreeSet::new(),
            poses: BTreeSet::new(),
            weapon_poses: BTreeSet::new(),
        }
    }

    fn error(&mut self, msg: impl Into<String>) {
        if self.mute {
            return;
        }
        self.diags.push(ManifestDiagnostic::error(format!(
            "{FACTION_FILE}: {}{}",
            self.prefix,
            msg.into()
        )));
    }

    fn warn(&mut self, msg: impl Into<String>) {
        if self.mute {
            return;
        }
        self.diags.push(ManifestDiagnostic::warning(format!(
            "{FACTION_FILE}: {}{}",
            self.prefix,
            msg.into()
        )));
    }

    /// A message from a check outside the checker, at its own severity.
    fn report(&mut self, d: ManifestDiagnostic) {
        match d.severity {
            DiagnosticSeverity::Error => self.error(d.message),
            DiagnosticSeverity::Warning => self.warn(d.message),
            _ => self.info(d.message),
        }
    }

    fn info(&mut self, msg: impl Into<String>) {
        if self.mute {
            return;
        }
        self.diags.push(ManifestDiagnostic::info(format!(
            "{FACTION_FILE}: {}{}",
            self.prefix,
            msg.into()
        )));
    }

    /// The table of `side.other()` for `key`: the other half's (`axis.vehicles`), or the top
    /// level's while the other half is checked.
    fn other_table(&self, side: Side, key: &str) -> String {
        if self.in_half {
            key.to_string()
        } else {
            format!("{}.{key}", side.other().as_str())
        }
    }

    /// Normalises a mod-relative path, or reports why it can't be used.
    fn rel(&mut self, what: &str, raw: &str) -> Option<String> {
        let norm = raw.trim().replace('\\', "/");
        let bad = norm.is_empty()
            || norm.starts_with('/')
            || norm.contains(':')
            || Path::new(&norm).components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            });
        if bad {
            self.error(format!(
                "{what}: \"{raw}\" must be a path inside the mod folder (no drive letters, no leading slash, no \"..\")."
            ));
            return None;
        }
        Some(
            norm.trim_start_matches("./")
                .trim_end_matches('/')
                .to_string(),
        )
    }

    /// A file that must exist and have one of `exts`.
    fn file(&mut self, what: &str, raw: &str, exts: &[&str]) -> Option<String> {
        let rel = self.rel(what, raw)?;
        let ext = ext_of(&rel);
        if !exts.contains(&ext.as_str()) {
            self.error(format!(
                "{what}: \"{rel}\" must be one of: {}.",
                exts.join(", ")
            ));
            return None;
        }
        if !self.root.join(&rel).is_file() {
            self.error(format!(
                "{what}: file \"{rel}\" not found in the mod folder."
            ));
            return None;
        }
        Some(rel)
    }

    /// A `place` list's image files, checked and made relative to the mod folder (a missing one
    /// left out: the game's image stays), and its auras' buffs by their full names.
    fn place_files(&mut self, label: &str, place: &mut [PlaceDef], inline_name: &str) {
        for (i, p) in place.iter_mut().enumerate() {
            self.place_file_entry(
                &format!("{label}.place[{i}]"),
                p,
                &format!("{inline_name}_place{i}"),
            );
        }
    }

    /// One place entry's image files and aura buff; `at` names it in the messages.
    fn place_file_entry(&mut self, at: &str, p: &mut PlaceDef, inline_name: &str) {
        {
            if let Some(raw) = p.image.take() {
                p.image = self.file(&format!("{at}.image"), &raw, vanilla::IMAGE_EXTS);
            }
            if let Some(raw) = p.destroyed.take() {
                p.destroyed = self.file(&format!("{at}.destroyed"), &raw, vanilla::IMAGE_EXTS);
            }
            if let Some(a) = p.aura.as_mut() {
                let b = a.buff.clone();
                match self.buff_ref(&format!("{at}.aura"), &b, inline_name) {
                    Some(name) => a.buff = BuffRef::Name(name),
                    None => p.aura = None,
                }
            }
        }
    }

    fn folder(&mut self, what: &str, raw: &str) -> Option<String> {
        let rel = self.rel(what, raw)?;
        if !self.root.join(&rel).is_dir() {
            self.error(format!(
                "{what}: folder \"{rel}\" not found in the mod folder."
            ));
            return None;
        }
        Some(rel)
    }

    /// Files in a mod folder (not recursive), sorted, as `(file name, mod-relative path)`.
    fn list_dir(&self, rel_dir: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(self.root.join(rel_dir))
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                    .filter(|n| !n.starts_with('.'))
                    .map(|n| {
                        let rel = if rel_dir.is_empty() {
                            n.clone()
                        } else {
                            format!("{rel_dir}/{n}")
                        };
                        (n, rel)
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }

    /// A numbered file set named by a prefix: `weapons/mosin` finds `mosin.wav`, `mosin1.wav`,
    /// `mosin2.wav`, ... A path with an extension names one file.
    fn numbered(&mut self, what: &str, raw: &str, exts: &[&str]) -> Vec<String> {
        let Some(rel) = self.rel(what, raw) else {
            return Vec::new();
        };
        if exts.contains(&ext_of(&rel).as_str()) {
            return self.file(what, &rel, exts).into_iter().collect();
        }
        let (dir, base) = match rel.rfind('/') {
            Some(i) => (rel[..i].to_string(), rel[i + 1..].to_string()),
            None => (String::new(), rel.clone()),
        };
        let mut exact: Vec<String> = Vec::new();
        let mut numbered: Vec<(u32, String)> = Vec::new();
        for (name, path) in self.list_dir(&dir) {
            if !exts.contains(&ext_of(&name).as_str()) {
                continue;
            }
            let stem = stem_of(&name);
            if stem.eq_ignore_ascii_case(&base) {
                exact.push(path);
            } else if let Some((pfx, n)) = split_number(stem) {
                if pfx.eq_ignore_ascii_case(&base) {
                    numbered.push((n, path));
                }
            }
        }
        numbered.sort();
        let mut out = exact;
        out.extend(numbered.into_iter().map(|(_, p)| p));
        if out.is_empty() {
            self.error(format!(
                "{what}: no {} files named \"{base}\" or \"{base}1\", \"{base}2\", ... in \"{}\".",
                exts.join("/"),
                if dir.is_empty() {
                    "the mod folder"
                } else {
                    &dir
                }
            ));
        }
        out
    }

    fn lines_file(&mut self, what: &str, raw: &str) -> Vec<String> {
        let Some(rel) = self.file(what, raw, &["txt"]) else {
            return Vec::new();
        };
        match fs::read_to_string(self.root.join(&rel)) {
            Ok(text) => text
                .trim_start_matches('\u{feff}')
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(|l| l.to_string())
                .collect(),
            Err(e) => {
                self.error(format!("{what}: can't read \"{rel}\" ({e})."));
                Vec::new()
            }
        }
    }

    /// The file's halves: the side it `replaces`, and its `[allied]` or `[axis]` table if any.
    fn resolve_file(
        &mut self,
        f: &FactionFile,
    ) -> (Option<ResolvedFaction>, Option<ResolvedFaction>) {
        let other_side = f.replaces.other();
        let (same, other) = match f.replaces {
            Side::Allied => (&f.allied, &f.axis),
            Side::Axis => (&f.axis, &f.allied),
        };
        if same.is_some() {
            self.error(format!(
                "[{}]: this file replaces the {}, so that side's keys go at the top level; a [{}] table is for the other side.",
                f.replaces.as_str(),
                f.replaces.label(),
                other_side.as_str()
            ));
        }
        self.held = vec![f.replaces];
        if other.is_some() {
            self.held.push(other_side);
        }
        let main = self.resolve(f);
        let half = other.as_ref().and_then(|h| {
            let g = FactionFile {
                replaces: other_side,
                name: h.name.clone().unwrap_or_else(|| f.name.clone()),
                side_name: h.side_name.clone(),
                description: h.description.clone().or_else(|| f.description.clone()),
                units: h.units.clone(),
                spawn_swap: h.spawn_swap.clone(),
                classes: h.classes.clone(),
                names: h.names.clone(),
                voices: h.voices.clone(),
                vehicles: h.vehicles.clone(),
                vehicle_variants: h.vehicle_variants.clone(),
                skills: h.skills.clone(),
                ranks: h.ranks.clone(),
                intro: h.intro.clone(),
                allied: None,
                axis: None,
                ..f.clone()
            };
            self.in_half = true;
            self.prefix = format!("{}.", other_side.as_str());
            let mut r = self.resolve(&g);
            self.in_half = false;
            self.prefix.clear();
            if let (Some(r), Some(id)) = (r.as_mut(), h.id.as_ref()) {
                r.side_id = id.clone();
            }
            r
        });
        if let Some(id) = other.as_ref().and_then(|h| h.id.as_ref()) {
            let ok = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !ok {
                self.error(format!(
                    "{}.id \"{id}\" must use only lowercase letters, digits and underscores.",
                    other_side.as_str()
                ));
            }
        }
        (main, half)
    }

    /// Runs `run` for a section both halves share: muted while checking the other half, which
    /// has the same copy.
    fn shared<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let was = self.mute;
        self.mute = was || self.in_half;
        let out = run(self);
        self.mute = was;
        out
    }

    fn resolve(&mut self, f: &FactionFile) -> Option<ResolvedFaction> {
        if self.in_half {
            // The header and weapon kinds were checked with the side the file replaces.
            self.mute = true;
        }
        if f.schema != FACTION_SCHEMA_VERSION {
            self.error(format!(
                "schema = {} is not supported; this QuarterMaster reads schema {FACTION_SCHEMA_VERSION}.",
                f.schema
            ));
            return None;
        }
        if f.id.is_empty()
            || !f
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            self.error(format!(
                "id \"{}\" must use only lowercase letters, digits and underscores.",
                f.id
            ));
        }
        self.mute = false;
        if f.name.trim().is_empty() {
            self.error("name can't be empty.");
        }
        let side = f.replaces;
        if self.held.is_empty() {
            self.held = vec![side];
        }

        // Weapons first: classes, pools and swaps can name the faction's new weapons.
        self.fid = f.id.clone();
        self.buff_names = f.buffs.keys().cloned().collect();
        self.inline_buffs.clear();
        self.variant_ids = f
            .vehicle_variants
            .iter()
            .chain(f.allied.iter().flat_map(|h| h.vehicle_variants.iter()))
            .chain(f.axis.iter().flat_map(|h| h.vehicle_variants.iter()))
            .map(|v| v.id.clone())
            .collect();
        self.poses = f
            .ordnance
            .iter()
            .filter(|o| o.kind.as_deref() == Some("launcher"))
            .filter_map(|o| o.pose.clone())
            .filter(|p| is_pose_name(p))
            .collect();
        self.weapon_poses = f
            .weapons
            .iter()
            .filter_map(|w| w.pose.as_ref())
            .chain(f.weapon_kinds.values().filter_map(|k| k.pose.as_ref()))
            .filter_map(|p| p.name.clone())
            .filter(|p| is_pose_name(p))
            .collect();
        let mut buffs = self.shared(|c| c.buffs(f));
        let weapons = self.shared(|c| c.weapons(f));
        let mut known: BTreeSet<String> = vanilla::WEAPONS
            .iter()
            .map(|(t, _)| t.to_string())
            .collect();
        for (w, _, _) in &weapons {
            known.insert(w.tag.clone());
        }

        let (frames, own_size, worn_from, holds) = self.units(f, side);
        let unit_art = self.unit_art(f, side);
        let (class_looks, class_look_units, class_look_holds) = self.class_looks(f, side);
        let class_look_own_size = class_looks
            .keys()
            .filter(|c| f.classes[*c].own_size)
            .cloned()
            .collect();
        let launchers = self.shared(|c| c.launchers(f));
        let mut spawn_swap = self.spawn_swap(f, &known);
        let standard_issue = self.standard_issue(f, side, &known);
        // A pick-up replaced: the game's AT rifle becomes the faction's weapon for its side.
        for (w, _, _) in &weapons {
            let Some(p) = &w.replaces_pickup else {
                continue;
            };
            if let Some(other) = spawn_swap.get(p) {
                self.error(format!(
                    "weapons ({}): replaces_pickup = \"{p}\", but the {p} pick-up already becomes {other} (spawn_swap or another weapon's replaces_pickup).",
                    w.tag
                ));
                continue;
            }
            spawn_swap.insert(p.clone(), w.tag.clone());
        }
        let mut pools = self.shared(|c| c.pools(f, &known));
        for (w, _, pool_names) in &weapons {
            for p in pool_names {
                let entry = pools.entry(p.clone()).or_default();
                if !entry.add.contains(&w.tag) {
                    entry.add.push(w.tag.clone());
                }
            }
        }
        let mut text: BTreeMap<String, String> = BTreeMap::new();
        for (w, t, _) in &weapons {
            if let Some(t) = t {
                text.insert(format!("weaponText_{}", w.tag), t.clone());
            }
        }
        let mut weapons: Vec<ResolvedWeapon> = weapons.into_iter().map(|(w, _, _)| w).collect();
        let classes = self.classes(f, side, &known, &mut text);
        let names = self.names(f, side);
        let voices = self.voices(f, side);
        let (mut sprites, sprite_sizes, sprite_variants) = self.shared(|c| c.sprites(&f.sprites));
        // A frame's own [sprites] rule is drawn as it says.
        let ruled: Vec<&str> = own_size
            .iter()
            .filter(|n| sprite_sizes.contains_key(*n))
            .map(|n| n.as_str())
            .collect();
        if !ruled.is_empty() {
            let units = ruled.join(", ");
            self.warn(if ruled.len() == 1 {
                format!("units: {units} has a [sprites] rule, which is used in place of own_size.")
            } else {
                format!("units: {units} have a [sprites] rule, which is used in place of own_size.")
            });
        }
        let grenade_reskins = self.shared(|c| c.ordnance_reskins(f, &mut sprites, &mut text));
        let ranks = self.ranks(f.ranks.as_ref(), side);
        let intro = self.intro(f.intro.as_ref(), side);
        let sounds = self.shared(|c| c.globals_map("sounds", &f.sounds, vanilla::AUDIO_EXTS));
        self.shared(|c| c.sound_names(f, &sounds));
        let sound_lines = self.shared(|c| {
            let mut diags = Vec::new();
            let root = c.root;
            let kept =
                crate::sounds::check_lines("[sound_lines]", &f.sound_lines, Some(root), &mut diags);
            for d in diags {
                c.report(d);
            }
            kept
        });
        let vehicles = self.vehicles(f, side);
        let vehicle_variants = self.vehicle_variants(f, side);
        let explosions = self.shared(|c| c.explosions(f));
        let ordnance = self.shared(|c| c.ordnance(f, &explosions));
        let mut skills = self.skills(f, side, &ordnance);
        let reskin_text: BTreeSet<String> = f
            .ordnance
            .iter()
            .filter_map(|g| vanilla::game_grenade(g.reskin.as_deref()?))
            .filter_map(|g| g.text.map(str::to_string))
            .filter(|k| text.contains_key(k))
            .collect();
        let was_mute = self.mute;
        self.mute = was_mute || self.in_half;
        for (k, v) in &f.text {
            if !is_identifier(k) {
                self.error(format!("text: \"{k}\" is not a valid game string name."));
                continue;
            }
            if reskin_text.contains(k) {
                self.warn(format!(
                    "text.{k}: an [[ordnance]] reskin's description sets it too; this one is used."
                ));
            }
            text.insert(k.clone(), v.clone());
        }
        let (strings, string_diags) = check_strings(&f.strings);
        for d in string_diags {
            self.report(d);
        }
        let hooks = f
            .hooks
            .as_ref()
            .and_then(|h| self.file("hooks.lua", &h.lua, &["lua"]));
        let perks = self.shared(|c| c.perks(f, side));
        let mut abilities = self.shared(|c| c.abilities(f, side, &ordnance));
        let conditions = self.shared(|c| c.conditions(f, side, &ordnance));
        let campaign = self.shared(|c| c.campaign(f, side));
        let waves = self.shared(|c| c.waves(f, side, &known));
        let civilians = self.shared(|c| c.civilians(f));
        let resources = self.shared(|c| c.resources(f));
        let bodies = self.shared(|c| c.bodies(f));
        let soldiers = self.shared(|c| c.soldiers(f));
        self.mute = was_mute;
        buffs.extend(std::mem::take(&mut self.inline_buffs));
        self.costs(
            f,
            &resources,
            &mut skills,
            &mut abilities,
            &mut buffs,
            &mut weapons,
        );

        Some(ResolvedFaction {
            id: f.id.clone(),
            side_id: f.id.clone(),
            name: f.name.trim().to_string(),
            replaces: side,
            side_name: f.side_name.clone(),
            description: f.description.clone(),
            frames,
            own_size,
            worn_from,
            unit_art,
            class_looks,
            class_look_units,
            class_look_own_size,
            holds,
            class_look_holds,
            launchers,
            weapons,
            spawn_swap,
            standard_issue,
            pools,
            classes,
            names,
            voices,
            text,
            strings,
            perks,
            abilities,
            conditions,
            campaign,
            waves,
            civilians,
            resources,
            bodies,
            soldiers,
            buffs,
            sprites,
            sprite_sizes,
            sprite_variants,
            sounds,
            sound_lines,
            vehicles,
            vehicle_variants,
            explosions,
            ordnance,
            grenade_reskins,
            skills,
            ranks,
            intro,
            hooks,
        })
    }

    /// `[[ordnance]]` entries with `reskin`: the game's grenade drawn with the faction's images
    /// and described with its text, folded into `[sprites]` and `[text]`. An image `[sprites]`
    /// gives as well keeps that one.
    fn ordnance_reskins(
        &mut self,
        f: &FactionFile,
        sprites: &mut BTreeMap<String, String>,
        text: &mut BTreeMap<String, String>,
    ) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut done = Vec::new();
        for (i, g) in f.ordnance.iter().enumerate() {
            let Some(key) = g.reskin.as_deref() else {
                continue;
            };
            let label = format!("ordnance[{i}] (reskin {key})");
            let Some(game) = vanilla::game_grenade(key) else {
                let keys: Vec<&str> = vanilla::GAME_GRENADES.iter().map(|g| g.key).collect();
                self.error(format!(
                    "{label}: the game has no grenade \"{key}\"; a reskin names one of {}.",
                    keys.join(", ")
                ));
                continue;
            };
            if !g.id.is_empty() {
                self.error(format!(
                    "{label}: use either reskin or id, not both (id adds ordnance of the faction's own)."
                ));
                continue;
            }
            if !seen.insert(key) {
                self.error(format!(
                    "{label}: {} is reskinned more than once.",
                    game.what
                ));
                continue;
            }
            let ignored: Vec<&str> = [
                ("kind", g.kind.is_some()),
                ("name", g.name.is_some()),
                ("explosion", g.explosion.is_some()),
                ("range", g.range.is_some()),
                ("cooldown", g.cooldown.is_some()),
                ("tension", g.tension.is_some()),
                ("spin", g.spin.is_some()),
                ("pose", g.pose.is_some()),
                ("impact", g.impact),
                ("skill", g.skill.is_some()),
                ("replaces", g.replaces.is_some()),
                ("sides", g.sides.is_some()),
                ("replaces_frag", g.replaces_frag),
                ("replaces_rifle_grenade", g.replaces_rifle_grenade),
                ("shots", g.shots.is_some()),
                ("spread", g.spread.is_some()),
                ("delay", g.delay.is_some()),
                ("interval", g.interval.is_some()),
                ("replaces_mortar", g.replaces_mortar),
                ("replaces_artillery", g.replaces_artillery),
                ("plane", g.plane.is_some()),
                ("contents", g.contents.is_some()),
                ("replaces_bombing", g.replaces_bombing),
                ("replaces_strafing", g.replaces_strafing),
                ("replaces_drop", g.replaces_drop),
            ]
            .iter()
            .filter(|(_, set)| *set)
            .map(|(k, _)| *k)
            .collect();
            if !ignored.is_empty() {
                let (what, keys) = (game.what, ignored.join(", "));
                self.warn(if ignored.len() == 1 {
                    format!("{label}: a reskin changes how {what} looks and reads; {keys} is left out (the game shows no grenade name, so put it in the description).")
                } else {
                    format!("{label}: a reskin changes how {what} looks and reads; {keys} are left out (the game shows no grenade name, so put it in the description).")
                });
            }
            if g.sprite.is_none()
                && g.pack_sprite.is_none()
                && g.loot_sprite.is_none()
                && g.description.is_none()
            {
                self.warn(format!(
                    "{label}: sets nothing; give sprite, pack_sprite, loot_sprite or description."
                ));
                continue;
            }
            let mut put = |this: &mut Self,
                           part: &str,
                           global: Option<&str>,
                           raw: &Option<String>,
                           missing: &str| {
                let Some(raw) = raw else { return };
                let Some(global) = global else {
                    this.warn(format!(
                        "{label}.{part}: {} {missing}; it is left out.",
                        game.what
                    ));
                    return;
                };
                if game.loot == Some(game.thrown)
                    && global == game.thrown
                    && part != "sprite"
                    && g.sprite.is_some()
                {
                    this.warn(format!(
                        "{label}.{part}: {} flies as its loot image, so sprite and loot_sprite are one image; sprite is used.",
                        game.what
                    ));
                    return;
                }
                let Some(p) = this.file(&format!("{label}.{part}"), raw, vanilla::IMAGE_EXTS)
                else {
                    return;
                };
                if sprites.contains_key(global) {
                    this.warn(format!(
                        "{label}.{part}: [sprites] sets {global} too; that one is used."
                    ));
                    return;
                }
                sprites.insert(global.to_string(), p);
            };
            put(self, "sprite", Some(game.thrown), &g.sprite, "");
            put(
                self,
                "pack_sprite",
                game.pack,
                &g.pack_sprite,
                "is not drawn on soldiers",
            );
            put(
                self,
                "loot_sprite",
                game.loot,
                &g.loot_sprite,
                "is never loot",
            );
            if let Some(d) = &g.description {
                match game.text {
                    Some(k) => {
                        text.insert(k.to_string(), d.clone());
                    }
                    None => self.warn(format!("{label}.description: {} is never loot, so the game shows no text for it; it is left out.", game.what)),
                }
            }
            done.push(key.to_string());
        }
        done
    }

    fn explosions(&mut self, f: &FactionFile) -> Vec<ResolvedExplosion> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, e) in f.explosions.iter().enumerate() {
            let name = e.replaces.as_ref().unwrap_or(&e.id);
            let label = format!("explosions[{i}] ({name})");
            let game = e.replaces.as_deref().and_then(vanilla::game_explosion);
            if e.replaces.is_some() {
                if game.is_none() {
                    self.error(format!(
                        "{label}.replaces: not one of the game's explosions; use one of: {}.",
                        vanilla::explosion_names()
                    ));
                    continue;
                }
                if !e.id.is_empty() || e.based_on.is_some() || e.impact || e.solid_shot {
                    self.error(format!(
                        "{label}: replaces changes the numbers of the game's explosion; id, based_on, impact and solid_shot are for a new one."
                    ));
                    continue;
                }
                if !seen.insert(game.unwrap_or_default().to_string()) {
                    self.error(format!("{label}: another entry replaces this one too."));
                    continue;
                }
            } else if !is_local_id(&e.id) {
                self.error(format!(
                    "{label}: id must use only lowercase letters, digits and underscores."
                ));
                continue;
            }
            if game.is_none() && !seen.insert(e.id.clone()) {
                self.error(format!("{label}: another explosion has this id."));
                continue;
            }
            let based_on = e.based_on.clone().unwrap_or_else(|| "frag".to_string());
            if vanilla::game_explosion(&based_on).is_none() {
                self.error(format!(
                    "{label}: based_on \"{based_on}\" is not one of the game's explosions; use one of: {}.",
                    vanilla::explosion_names()
                ));
                continue;
            }
            let mut numbers = BTreeMap::new();
            for (key, value) in [
                ("size", e.size),
                ("atRadius", e.at_radius),
                ("atDamage", e.at_damage),
                ("blastRadius", e.blast_radius),
                ("blastDamage", e.blast_damage),
                ("demoRadius", e.demo_radius),
                ("fragRadius", e.frag_radius),
                ("fragDamage", e.frag_damage),
                ("moraleHit", e.morale_hit),
                ("stunRange", e.stun_range),
                ("stunTime", e.stun_time),
                ("crater", e.crater),
            ] {
                let Some(v) = value else { continue };
                if !v.is_finite() || v < 0.0 {
                    self.error(format!("{label}: {} can't be negative.", snake(key)));
                    continue;
                }
                numbers.insert(key.to_string(), v);
            }
            if e.solid_shot && !e.impact {
                self.error(format!(
                    "{label}: solid_shot is the damage of an impact explosion along its line; set impact = true too."
                ));
                continue;
            }
            if e.impact {
                let ignored: Vec<&str> = [
                    ("size", e.size),
                    ("at_radius", e.at_radius),
                    ("at_damage", e.at_damage),
                    ("blast_radius", e.blast_radius),
                    ("blast_damage", e.blast_damage),
                    ("demo_radius", e.demo_radius),
                    ("stun_range", e.stun_range),
                    ("stun_time", e.stun_time),
                    ("crater", e.crater),
                ]
                .into_iter()
                .filter(|(_, v)| v.is_some())
                .map(|(k, _)| k)
                .collect();
                if !ignored.is_empty() {
                    self.warn(format!(
                        "{label}: an impact explosion has no blast, smoke or crater; {} {} ignored (frag_radius, frag_damage and morale_hit count).",
                        ignored.join(", "),
                        if ignored.len() == 1 { "is" } else { "are" }
                    ));
                }
            }
            out.push(ResolvedExplosion {
                id: if game.is_some() {
                    String::new()
                } else {
                    format!("{}:{}", f.id, e.id)
                },
                replaces: game.map(str::to_string),
                based_on,
                numbers,
                impact: e.impact,
                solid_shot: e.solid_shot,
            });
        }
        out
    }

    fn ordnance(
        &mut self,
        f: &FactionFile,
        explosions: &[ResolvedExplosion],
    ) -> Vec<ResolvedOrdnance> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut skills: BTreeSet<(String, u32)> = BTreeSet::new();
        // Each kind's swap of the game's own: the one grenade of the faction that has it.
        let mut swaps: BTreeMap<(String, Side), String> = BTreeMap::new();
        for (i, g) in f.ordnance.iter().enumerate() {
            if g.reskin.is_some() {
                // Read by ordnance_reskins.
                continue;
            }
            let label = format!("ordnance[{i}] ({})", g.id);
            if g.id.is_empty() {
                self.error(format!(
                    "ordnance[{i}]: needs id = \"<new id>\" for ordnance of the faction's own, or reskin = \"<game grenade>\" to change one of the game's."
                ));
                continue;
            }
            if g.pack_sprite.is_some() || g.loot_sprite.is_some() {
                self.warn(format!("{label}: pack_sprite and loot_sprite are for a reskin of one of the game's grenades; they are left out."));
            }
            if !is_local_id(&g.id) {
                self.error(format!(
                    "{label}: id must use only lowercase letters, digits and underscores."
                ));
                continue;
            }
            if !seen.insert(g.id.clone()) {
                self.error(format!("{label}: another [[ordnance]] entry has this id."));
                continue;
            }
            let kind = g.kind.as_deref().unwrap_or("thrown");
            // (kind, the game's explosion when left out, the swap key, what it stands in for)
            let Some(&(_, default_explosion)) = ORDNANCE_KINDS.iter().find(|k| k.0 == kind) else {
                self.error(format!(
                    "{label}: kind must be \"thrown\" (a hand grenade), \"rifle\" (a rifle grenade), \"launcher\" (a launcher's round), \"mortar\", \"artillery\", \"airstrike\", \"drop\", \"loiter\" (a drone) or \"lands\" (an aircraft that lands), not \"{kind}\"."
                ));
                continue;
            };
            let is_drop = kind == "drop";
            let is_lands = kind == "lands";
            let has_plane = kind == "airstrike" || is_drop;
            let plane = match &g.plane {
                Some(p) if has_plane => {
                    match self.file(&format!("{label}.plane"), p, vanilla::IMAGE_EXTS) {
                        Some(p) => Some(p),
                        None => continue,
                    }
                }
                Some(_) => {
                    self.warn(format!(
                        "{label}: plane is for an air strike or a drop; it is left out."
                    ));
                    None
                }
                None => None,
            };
            let mut contents: Vec<String> = Vec::new();
            if let Some(list) = &g.contents {
                if !is_drop && !is_lands {
                    self.warn(format!(
                        "{label}: contents are for a drop or an aircraft's cargo; they are left out."
                    ));
                } else {
                    for item in list {
                        if !(item.starts_with("loot_") || item.starts_with("side_")) {
                            self.warn(format!(
                                "{label}.contents: \"{item}\" is not one of the game's loot names (loot_medPack, loot_ration, side_<gun>, ...)."
                            ));
                        }
                    }
                    contents = list.clone();
                }
            }
            if is_drop && g.explosion.is_some() {
                self.warn(format!(
                    "{label}: a drop has no explosion; explosion is left out."
                ));
            }
            // Flies to where it is aimed, one at a time: a thrown or rifle grenade, a launcher's round.
            let thrown_or_rifle = matches!(kind, "thrown" | "rifle" | "launcher");
            let noun = match kind {
                "launcher" => "launcher's round".to_string(),
                k => format!("{k} grenade"),
            };
            let is_loiter = kind == "loiter";
            let sprite = match &g.sprite {
                Some(s) => match self.file(&format!("{label}.sprite"), s, vanilla::IMAGE_EXTS) {
                    Some(p) => Some(p),
                    None => continue,
                },
                None if thrown_or_rifle || is_loiter || is_lands => {
                    let what = if is_lands {
                        "n aircraft".to_string()
                    } else if is_loiter {
                        " drone".to_string()
                    } else {
                        format!(" {noun}")
                    };
                    self.error(format!(
                        "{label}: a{what} needs a sprite, the image it flies as."
                    ));
                    continue;
                }
                None => None,
            };
            if !thrown_or_rifle {
                if g.shots == Some(0) {
                    self.error(format!("{label}: shots must be 1 or more."));
                }
                if is_drop && g.spread.is_some() {
                    self.warn(format!(
                        "{label}: a drop lands on the spot; spread is left out."
                    ));
                }
                if is_loiter && g.spread.is_some() {
                    self.warn(format!(
                        "{label}: a drone circles the spot (radius); spread is left out."
                    ));
                }
                if is_lands && g.spread.is_some() {
                    self.warn(format!(
                        "{label}: an aircraft comes down on the spot; spread is left out."
                    ));
                }
            } else if (g.shots.is_some() && g.guided.is_none()) || g.spread.is_some() {
                self.warn(format!(
                    "{label}: shots and spread are for a mortar, artillery or an air strike; a {noun} is one at a time."
                ));
            } else if g.shots == Some(0) {
                // A guided round called in: its shots are fired in one above the other.
                self.error(format!("{label}: shots must be 1 or more."));
            }
            if g.spread.is_some_and(|v| !v.is_finite() || v < 0.0) {
                self.error(format!("{label}: spread can't be negative."));
            }
            // The wait before a call-in comes, and between its shells or hits.
            let has_delay = matches!(kind, "artillery" | "airstrike" | "drop");
            let has_interval = matches!(kind, "artillery" | "airstrike");
            for (key, value, fits, what) in [
                (
                    "delay",
                    g.delay,
                    has_delay,
                    "a barrage, an air strike or a drop",
                ),
                (
                    "interval",
                    g.interval,
                    has_interval,
                    "a barrage or an air strike",
                ),
            ] {
                match value {
                    Some(_) if !fits => {
                        self.warn(format!("{label}: {key} is for {what}; it is left out."))
                    }
                    Some(v) if !v.is_finite() || v < 0.0 => {
                        self.error(format!("{label}: {key} can't be negative."))
                    }
                    _ => {}
                }
            }
            // The faction's own explosion, a preset by name, or a game explosion tag; the
            // game's own for the kind when left out.
            let wanted = g
                .explosion
                .clone()
                .unwrap_or_else(|| default_explosion.to_string());
            let explosion = if is_drop {
                String::new()
            } else if let Some(e) = explosions
                .iter()
                .find(|e| e.id == format!("{}:{wanted}", f.id))
            {
                e.id.clone()
            } else if let Some(tag) = vanilla::game_explosion(&wanted) {
                tag.to_string()
            } else if vanilla::GAME_EFFECTS.contains(&wanted.as_str()) {
                // One of the game's own grenade effects (smoke, fire, ...), by name.
                wanted.clone()
            } else if wanted.contains(':') {
                self.warn(format!(
                    "{label}: explosion \"{wanted}\" is not in this file; it has to be one another mod or a mod's Lua registers, or the game makes a small one."
                ));
                wanted.clone()
            } else {
                self.error(format!(
                    "{label}: explosion \"{wanted}\" is not an explosion of this faction, one of the game's ({}), or one of its grenade effects ({}).",
                    vanilla::explosion_names(),
                    vanilla::GAME_EFFECTS.join(", ")
                ));
                continue;
            };
            for (what, v) in [
                ("range", g.range),
                ("cooldown", g.cooldown),
                ("tension", g.tension),
            ] {
                if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
                    self.error(format!("{label}: {what} can't be negative."));
                }
            }
            if g.range == Some(0.0) {
                self.error(format!("{label}: range must be more than 0."));
            }
            if g.spin.is_some_and(|v| !v.is_finite() || v < 0.0) {
                self.error(format!("{label}: spin can't be negative."));
            }
            if g.impact && kind != "thrown" {
                self.warn(format!(
                    "{label}: impact is for a thrown grenade; a {kind} goes off as the game's own, and impact is left out."
                ));
            }
            if g.spin.is_some() && kind != "thrown" {
                self.warn(format!(
                    "{label}: spin is for a thrown grenade; a {kind} flies as the game's own, and spin is left out."
                ));
            }
            if let Some(p) = &g.pose {
                if kind != "launcher" {
                    self.warn(format!(
                        "{label}: pose is a launcher's; a {kind} is fired in the game's own frames, and pose is left out."
                    ));
                } else if !is_pose_name(p) {
                    self.error(format!(
                        "{label}: pose \"{p}\" is one word of letters and digits, such as \"at4\"."
                    ));
                }
            }
            let (mut skill_class, mut skill_slot, mut skill_unlock, mut skill_icon) =
                (None, None, None, None);
            let (mut skill_backdrop, mut skill_sprite_icon) = (false, false);
            if let Some(s) = &g.skill {
                if !vanilla::is_spec(&s.class) {
                    self.error(format!(
                        "{label}.skill: \"{}\" is not a class; use one of: {}.",
                        s.class,
                        vanilla::SPECS
                            .iter()
                            .map(|(k, _)| *k)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                } else if s.slot == 0 {
                    self.error(format!("{label}.skill: slot must be 1 or more: 1 to 3 are the class's own skills, 4 and up new ones."));
                } else if !skills.insert((s.class.clone(), s.slot)) {
                    self.error(format!(
                        "{label}.skill: another [[ordnance]] entry already takes {} skill {}.",
                        s.class, s.slot
                    ));
                } else {
                    if !self.held.contains(&Side::Allied) {
                        self.warn(format!(
                            "{label}.skill: class skills are the player's, and the player commands the Allies; on the Axis side it is never used."
                        ));
                    }
                    skill_class = Some(s.class.clone());
                    skill_slot = Some(s.slot);
                    if let Some(u) = s.unlock {
                        if u >= 1 {
                            skill_unlock = Some(u);
                        } else {
                            self.error(format!("{label}.skill: unlock must be 1 or more (the skill level it comes with)."));
                        }
                    }
                    if let Some(icon) = &s.icon {
                        skill_icon =
                            self.file(&format!("{label}.skill.icon"), icon, vanilla::IMAGE_EXTS);
                    }
                    if s.sprite_icon {
                        if s.icon.is_some() {
                            self.warn(format!("{label}.skill: icon and sprite_icon are one or the other; the icon is used."));
                        } else if sprite.is_none() {
                            self.warn(format!("{label}.skill: sprite_icon makes the sprite the icon, and there is no sprite; it is left out."));
                        } else {
                            skill_sprite_icon = true;
                        }
                    }
                    if s.backdrop {
                        if s.icon.is_none() {
                            self.warn(format!(
                                "{label}.skill: backdrop puts the icon on the blank skill button, and there is no icon; for the sprite, use sprite_icon."
                            ));
                        } else {
                            skill_backdrop = true;
                        }
                    }
                }
            }
            // What it stands in for, and whose: (name, sides).
            let mut wanted: Vec<(String, Vec<Side>)> = Vec::new();
            let default_sides = g.sides.map_or_else(|| self.held.clone(), SideWord::sides);
            match &g.replaces {
                Some(Replaces::One(n)) => wanted.push((n.clone(), default_sides.clone())),
                Some(Replaces::Many(list)) => {
                    for n in list {
                        wanted.push((n.clone(), default_sides.clone()));
                    }
                }
                Some(Replaces::PerSide(map)) => {
                    if g.sides.is_some() {
                        self.warn(format!(
                            "{label}: sides goes with replaces = \"<name>\" or a list; a table names each one's side itself, so sides is left out."
                        ));
                    }
                    for (n, w) in map {
                        wanted.push((n.clone(), w.sides()));
                    }
                }
                None => {
                    if g.sides.is_some() {
                        self.warn(format!(
                            "{label}: sides says whose game ordnance it stands in for, and there is no replaces; it is left out."
                        ));
                    }
                }
            }
            for (key, name) in OLD_REPLACES_KEYS {
                let on = match *key {
                    "replaces_frag" => g.replaces_frag,
                    "replaces_rifle_grenade" => g.replaces_rifle_grenade,
                    "replaces_mortar" => g.replaces_mortar,
                    "replaces_artillery" => g.replaces_artillery,
                    "replaces_bombing" => g.replaces_bombing,
                    "replaces_strafing" => g.replaces_strafing,
                    _ => g.replaces_drop,
                };
                if on {
                    wanted.push((name.to_string(), self.held.clone()));
                }
            }
            let mut bad = false;
            let mut targets: BTreeMap<String, String> = BTreeMap::new();
            for (name, sides) in wanted {
                let Some(&(_, kinds, what)) = vanilla::GAME_ORDNANCE.iter().find(|o| o.0 == name)
                else {
                    self.error(format!(
                        "{label}.replaces: the game has no ordnance \"{name}\"; it has {}.",
                        vanilla::GAME_ORDNANCE
                            .iter()
                            .map(|o| o.0)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                    bad = true;
                    continue;
                };
                if !kinds.contains(&kind) {
                    self.error(format!(
                        "{label}: {name} takes kind = \"{}\"; this one is \"{kind}\".",
                        kinds.join("\" or \"")
                    ));
                    bad = true;
                    continue;
                }
                for s in &sides {
                    if let Some(other) = swaps.get(&(name.clone(), *s)) {
                        self.error(format!(
                            "{label}: {other} already replaces {what} for the {}; only one entry can.",
                            s.label()
                        ));
                        bad = true;
                    }
                }
                if bad {
                    continue;
                }
                for s in &sides {
                    swaps.insert((name.clone(), *s), g.id.clone());
                }
                if name == "supply_drop" && sides == vec![Side::Axis] {
                    self.warn(format!(
                        "{label}: supply crates are the Allies'; on the Axis side the supply drop is never used."
                    ));
                }
                let reached: Vec<&str> = sides
                    .iter()
                    .filter(|s| !self.held.contains(s))
                    .map(|s| s.label())
                    .collect();
                if !reached.is_empty() {
                    self.info(format!(
                        "{label}: it stands in for {what} for the {}, a side this faction doesn't replace; that applies while no other mod's faction holds it.",
                        reached.join(" and ")
                    ));
                }
                if let Some(w) = side_word(&sides) {
                    targets.insert(name, w);
                }
            }
            if g.speed.is_some_and(|v| v <= 0.0) {
                self.error(format!("{label}.speed must be more than 0."));
                bad = true;
            }
            if g.speed.is_some() && !thrown_or_rifle && !is_loiter && !is_lands {
                self.warn(format!(
                    "{label}: speed is for a thrown or rifle grenade, a launcher's round, a drone or an aircraft; a {kind} has none. It is left out."
                ));
            }
            if let Some(w) = g.wall_immune {
                if w < 0.0 {
                    self.error(format!("{label}.wall_immune: seconds, no less than 0."));
                    bad = true;
                }
            }
            if let Some(p) = g.wall_pass {
                if !(0.0..=100.0).contains(&p) {
                    self.error(format!("{label}.wall_pass: a percent from 0 to 100."));
                    bad = true;
                }
            }
            if let Some([near, far]) = g.wall_pass_range {
                if near < 0.0 || far < near {
                    self.error(format!(
                        "{label}.wall_pass_range: [near, far], no less than 0 and near first."
                    ));
                    bad = true;
                }
                if g.wall_pass.is_none() {
                    self.warn(format!(
                        "{label}: wall_pass_range does nothing without wall_pass."
                    ));
                }
            }
            if let Some(s) = g.scatter {
                let (a, b) = s.shares();
                if a < 0.0 || b < 0.0 || a > 2.0 || b > 2.0 {
                    self.error(format!(
                        "{label}.scatter: a share of the throw's distance from 0 to 2 (the game's skill throw: 0.125)."
                    ));
                    bad = true;
                }
            }
            let walls = g.wall_immune.is_some()
                || g.wall_pass.is_some()
                || g.wall_pass_range.is_some()
                || g.scatter.is_some();
            if walls && !thrown_or_rifle {
                self.warn(format!(
                    "{label}: wall_immune, wall_pass, wall_pass_range and scatter are for a thrown or rifle grenade or a launcher's round; a {kind} has none. They are left out."
                ));
            }
            let mut guided = None;
            if let Some(gd) = &g.guided {
                if is_loiter && g.drops.is_some() {
                    self.warn(format!(
                        "{label}: guided is how a drone dives; one with drops never dives. It is left out."
                    ));
                } else if thrown_or_rifle || is_loiter {
                    let mut diags = Vec::new();
                    guided = resolve_guided(&format!("{label}.guided"), gd, &mut diags);
                    for d in diags {
                        if d.severity == crate::manifest::DiagnosticSeverity::Error {
                            bad = true;
                        }
                        self.report(d);
                    }
                } else {
                    self.warn(format!(
                        "{label}: guided is for a thrown or rifle grenade, a launcher's round or a drone; a {kind} goes where it is sent. It is left out."
                    ));
                }
            }
            let mut drone = None;
            if is_loiter {
                let mut diags = Vec::new();
                drone = resolve_drone(&label, g, &f.id, &f.ordnance, &mut diags);
                for d in diags {
                    if d.severity == crate::manifest::DiagnosticSeverity::Error {
                        bad = true;
                    }
                    self.report(d);
                }
                if g.drops.is_some() && g.explosion.is_some() {
                    self.warn(format!(
                        "{label}: a drone with drops has no warhead of its own (shot down, it only crashes); explosion is left out."
                    ));
                }
            } else if is_lands {
                if g.loiter.is_some() || g.radius.is_some() || g.drops.is_some() {
                    self.warn(format!(
                        "{label}: loiter, radius and drops are for a drone (kind = \"loiter\"); an aircraft has none. They are left out."
                    ));
                }
            } else if g.loiter.is_some()
                || g.radius.is_some()
                || g.drops.is_some()
                || g.health.is_some()
                || g.shot_chance.is_some()
            {
                self.warn(format!(
                    "{label}: loiter, radius, drops, health and shot_chance are for a drone (kind = \"loiter\") or an aircraft (kind = \"lands\"); a {kind} has none. They are left out."
                ));
            }
            let mut aircraft = None;
            if is_lands {
                let mut diags = Vec::new();
                let sides = self.held.clone();
                let checked = resolve_aircraft(&label, g, &sides, &mut diags);
                for d in diags {
                    if d.severity == crate::manifest::DiagnosticSeverity::Error {
                        bad = true;
                    }
                    self.report(d);
                }
                // Its files are checked even when a number is wrong, so every mistake shows.
                let mut wreck = None;
                if let Some(w) = &g.wreck {
                    match self.file(&format!("{label}.wreck"), w, vanilla::IMAGE_EXTS) {
                        Some(p) => wreck = Some(p),
                        None => bad = true,
                    }
                }
                let mut overlays = Vec::new();
                if let Some(list) = &g.overlays {
                    overlays = self.overlays(&label, list);
                    if overlays.len() < list.len() {
                        bad = true;
                    }
                }
                if let Some(mut a) = checked {
                    a.wreck = wreck;
                    a.overlays = overlays;
                    aircraft = Some(a);
                }
            } else if g.hover.is_some()
                || g.land
                || g.size.is_some()
                || !g.soldiers.is_empty()
                || g.cargo.is_some()
                || g.heal.is_some()
                || g.wreck.is_some()
                || g.overlays.is_some()
            {
                self.warn(format!(
                    "{label}: {AIRCRAFT_KEYS} are for an aircraft (kind = \"lands\"); a {kind} has none. They are left out."
                ));
            }
            let mut vehicle_damage = None;
            if let Some(map) = &g.vehicle_damage {
                if is_drop {
                    self.warn(format!(
                        "{label}: vehicle_damage is for what explodes; a drop has no explosion. It is left out."
                    ));
                } else {
                    let mut kept = BTreeMap::new();
                    for (key, &m) in map {
                        let at = format!("{label}.vehicle_damage");
                        if key != "default" && !self.vehicle_key_ok(&at, key, true) {
                            continue;
                        }
                        if !m.is_finite() || m < 0.0 {
                            self.error(format!(
                                "{at}.{key}: a multiplier, 0 or more (1 is the explosion's own damage, 0 none)."
                            ));
                            bad = true;
                            continue;
                        }
                        kept.insert(key.clone(), m);
                    }
                    vehicle_damage = (!kept.is_empty()).then_some(kept);
                }
            }
            if bad {
                continue;
            }
            out.push(ResolvedOrdnance {
                id: format!("{}:{}", f.id, g.id),
                kind: kind.to_string(),
                name: g.name.clone(),
                description: g.description.clone(),
                sprite,
                explosion,
                range: g.range,
                cooldown: g.cooldown,
                tension: g.tension,
                spin: if kind == "thrown" { g.spin } else { None },
                impact: kind == "thrown" && g.impact,
                skill_class,
                skill_slot,
                skill_unlock,
                skill_icon,
                skill_backdrop,
                skill_sprite_icon,
                speed: if thrown_or_rifle || is_loiter || is_lands {
                    g.speed
                } else {
                    None
                },
                pose: if kind == "launcher" && g.pose.as_deref().is_some_and(is_pose_name) {
                    g.pose.clone()
                } else {
                    None
                },
                replaces: targets,
                shots: if thrown_or_rifle && guided.is_none() {
                    None
                } else {
                    g.shots
                },
                spread: if thrown_or_rifle || is_drop || is_lands {
                    None
                } else {
                    g.spread
                },
                delay: g.delay.filter(|_| has_delay),
                interval: g.interval.filter(|_| has_interval),
                plane,
                contents,
                wall_immune: g.wall_immune.filter(|_| thrown_or_rifle),
                wall_pass: g.wall_pass.filter(|_| thrown_or_rifle),
                wall_pass_range: g.wall_pass_range.filter(|_| thrown_or_rifle),
                scatter: g.scatter.filter(|_| thrown_or_rifle),
                vehicle_damage,
                guided,
                drone,
                aircraft,
            });
        }
        out
    }

    fn skills(
        &mut self,
        f: &FactionFile,
        side: Side,
        ordnance: &[ResolvedOrdnance],
    ) -> Vec<ResolvedSkill> {
        let mut out = Vec::new();
        // The class skills the faction's ordnance already takes.
        let mut taken: BTreeSet<(String, u32)> = ordnance
            .iter()
            .filter_map(|o| Some((o.skill_class.clone()?, o.skill_slot?)))
            .collect();
        let specs = || {
            vanilla::SPECS
                .iter()
                .map(|(k, _)| *k)
                .collect::<Vec<_>>()
                .join(", ")
        };
        for (i, s) in f.skills.iter().enumerate() {
            let label = format!("skills[{i}] ({} skill {})", s.class, s.slot);
            if !vanilla::is_spec(&s.class) {
                self.error(format!(
                    "{label}: \"{}\" is not a class; use one of: {}.",
                    s.class,
                    specs()
                ));
                continue;
            }
            if s.slot == 0 {
                self.error(format!("{label}: slot must be 1 or more: 1 to 3 are the class's own skills, 4 and up new ones."));
                continue;
            }
            if !taken.insert((s.class.clone(), s.slot)) {
                self.error(format!(
                    "{label}: another [[skills]] or [[ordnance]] entry already takes {} skill {}.",
                    s.class, s.slot
                ));
                continue;
            }
            let actions = [
                s.game.is_some(),
                s.ordnance.is_some(),
                s.remove,
                s.buff.is_some(),
            ]
            .iter()
            .filter(|a| **a)
            .count();
            if actions > 1 {
                self.error(format!(
                    "{label}: game, ordnance, buff and remove are one or the other."
                ));
                continue;
            }
            if s.slot > 3 && actions == 0 {
                self.error(format!(
                    "{label}: skill {} is a new skill; it needs game, ordnance or buff.",
                    s.slot
                ));
                continue;
            }
            let buff = match &s.buff {
                Some(r) => self.buff_ref(&label, r, &format!("skill_{}_{}", s.class, s.slot)),
                None => None,
            };
            if s.buff.is_none() && (s.buff_radius.is_some() || s.buff_targets.is_some()) {
                self.warn(format!(
                    "{label}: buff_radius and buff_targets go with buff; they are left out."
                ));
            }
            if s.buff_radius.is_some_and(|r| r < 0.0) {
                self.error(format!("{label}.buff_radius can't be less than 0."));
                continue;
            }
            if let Some(t) = &s.buff_targets {
                if !AURA_TARGETS.contains(&t.as_str()) {
                    self.error(format!(
                        "{label}.buff_targets: \"{t}\" is not one of {}.",
                        AURA_TARGETS.join(", ")
                    ));
                    continue;
                }
                if s.buff_radius.is_none() {
                    self.warn(format!(
                        "{label}: buff_targets needs buff_radius; without it only the soldier gets the buff."
                    ));
                }
            }
            let (mut game_class, mut game_slot) = (None, None);
            if let Some(g) = &s.game {
                let parsed = match g {
                    SkillGame::Slot(n) => Some((s.class.clone(), *n)),
                    SkillGame::Named(t) => match t.split_once(':') {
                        Some((c, n)) => n.parse::<u32>().ok().map(|n| (c.to_string(), n)),
                        None => t.parse::<u32>().ok().map(|n| (s.class.clone(), n)),
                    },
                };
                match parsed {
                    Some((c, n)) if vanilla::is_spec(&c) && (1..=3).contains(&n) => {
                        if c == "comms" && s.class != "comms" {
                            self.warn(format!(
                                "{label}.game: the radio operator's calls go through only for radio operators."
                            ));
                        }
                        game_class = Some(c);
                        game_slot = Some(n);
                    }
                    _ => {
                        self.error(format!(
                            "{label}.game: a game skill is 1, 2 or 3 (the class's own), or \"<class>:<slot>\" such as \"light:3\"."
                        ));
                        continue;
                    }
                }
            }
            let mut ord = None;
            if let Some(id) = &s.ordnance {
                let full = format!("{}:{id}", f.id);
                if ordnance.iter().any(|o| o.id == full) {
                    ord = Some(full);
                } else {
                    self.error(format!(
                        "{label}.ordnance: \"{id}\" is not an [[ordnance]] entry of this faction."
                    ));
                    continue;
                }
            }
            if s.unlock == Some(0) {
                self.error(format!(
                    "{label}: unlock must be 1 or more (the skill level it comes with)."
                ));
                continue;
            }
            if s.cooldown.is_some_and(|v| !v.is_finite() || v < 0.0) {
                self.error(format!("{label}: cooldown can't be negative."));
                continue;
            }
            let icon = match &s.icon {
                Some(p) => match self.file(&format!("{label}.icon"), p, vanilla::IMAGE_EXTS) {
                    Some(x) => Some(x),
                    None => continue,
                },
                None => None,
            };
            let mut sprite_icon = false;
            if s.sprite_icon {
                let has_sprite = ord
                    .as_ref()
                    .and_then(|id| ordnance.iter().find(|o| &o.id == id))
                    .is_some_and(|o| o.sprite.is_some());
                if ord.is_none() {
                    self.warn(format!(
                        "{label}: sprite_icon is for a skill with ordnance; it is left out."
                    ));
                } else if icon.is_some() {
                    self.warn(format!(
                        "{label}: icon and sprite_icon are one or the other; the icon is used."
                    ));
                } else if !has_sprite {
                    self.warn(format!("{label}: sprite_icon makes the ordnance's sprite the icon, and it has none; it is left out."));
                } else {
                    sprite_icon = true;
                }
            }
            if s.backdrop && icon.is_none() {
                self.warn(format!(
                    "{label}: backdrop puts the icon on the blank skill button, and there is no icon; for an ordnance's sprite, use sprite_icon."
                ));
            }
            if s.remove
                && (s.name.is_some()
                    || s.description.is_some()
                    || icon.is_some()
                    || s.cooldown.is_some()
                    || s.unlock.is_some())
            {
                self.warn(format!(
                    "{label}: a removed skill shows nothing; its other keys are left out."
                ));
            }
            if side == Side::Axis {
                self.warn(format!(
                    "{label}: class skills are the player's, and the player commands the Allies; on the Axis side it is never used."
                ));
            }
            out.push(ResolvedSkill {
                class: s.class.clone(),
                slot: s.slot,
                name: s.name.clone(),
                description: s.description.clone(),
                icon,
                cooldown: s.cooldown,
                unlock: s.unlock,
                game_class,
                game_slot,
                backdrop: s.backdrop && s.icon.is_some(),
                sprite_icon,
                ordnance: ord,
                remove: s.remove,
                buff_radius: buff.as_ref().and(s.buff_radius),
                buff_targets: buff.as_ref().and(s.buff_targets.clone()),
                buff,
                cost: s.cost.clone(),
            });
        }
        out
    }

    /// The unit frames by tag, and the frames (`<tag>_<frame>`) drawn at their file's size.
    fn units(&mut self, f: &FactionFile, side: Side) -> UnitArt {
        let mut by_variant: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (variant, def) in &f.units {
            if vanilla::variant_tag(side, variant).is_none() {
                if vanilla::variant_tag(side.other(), variant).is_some() {
                    self.error(format!(
                        "units.{variant}: \"{variant}\" is a unit of the {}, so it goes in [{}.{variant}] instead.",
                        side.other().label(),
                        self.other_table(side, "units")
                    ));
                    continue;
                }
                let valid: Vec<&str> = vanilla::variants(side).iter().map(|(v, _)| *v).collect();
                self.error(format!(
                    "units.{variant}: the {} have no \"{variant}\" unit; use one of: {}.",
                    side.label(),
                    valid.join(", ")
                ));
                continue;
            }
            if def.keep_game {
                if variant == "base" {
                    self.warn(
                        "units.base.keep_game: the base unit is the game's unless it has frames; leave [units.base] out to keep it."
                            .to_string(),
                    );
                } else if def.folder.is_some()
                    || !def.frames.is_empty()
                    || def.copy_from.is_some()
                    || def.own_size
                {
                    self.warn(format!(
                        "units.{variant}: keep_game keeps the game's art, so folder, frames, copy_from and own_size are ignored."
                    ));
                }
                continue;
            }
            let known = vanilla::frames(side, variant);
            let frames = self.art_frames(
                &format!("units.{variant}"),
                def.folder.as_deref(),
                &def.frames,
                &known,
                "this unit has",
            );
            by_variant.insert(variant.clone(), frames);
        }

        // copy_from fills gaps from another unit's faction frames as that unit is drawn: its own,
        // then those it copies in turn, nearest first (a cycle stops at a unit already visited).
        // A frame worn from another unit: (unit, frame) -> the unit it is that unit's frame of.
        let mut worn: BTreeMap<(String, String), String> = BTreeMap::new();
        let snapshot = by_variant.clone();
        for (variant, def) in &f.units {
            if def.keep_game {
                continue;
            }
            let Some(src) = &def.copy_from else { continue };
            if src == variant {
                self.error(format!(
                    "units.{variant}.copy_from can't name the unit itself."
                ));
                continue;
            }
            if vanilla::variant_tag(side, src).is_none() {
                self.error(format!(
                    "units.{variant}.copy_from: the {} have no \"{src}\" unit.",
                    side.label()
                ));
                continue;
            }
            if !snapshot.contains_key(src) {
                self.error(format!(
                    "units.{variant}.copy_from: \"{src}\" has no [units.{src}] section to copy from."
                ));
                continue;
            }
            let known = vanilla::frames(side, variant);
            let mut visited = BTreeSet::from([variant.clone()]);
            let mut next = Some(src.clone());
            while let Some(from) = next.take() {
                if !visited.insert(from.clone()) {
                    break;
                }
                let (Some(source), Some(target)) =
                    (snapshot.get(&from), by_variant.get_mut(variant))
                else {
                    break;
                };
                for (frame, path) in source {
                    if (known.contains(&frame.as_str()) || over_of(frame, &known))
                        && !target.contains_key(frame)
                    {
                        target.insert(frame.clone(), path.clone());
                        worn.insert((variant.clone(), frame.clone()), from.clone());
                    }
                }
                next = f
                    .units
                    .get(&from)
                    .filter(|d| !d.keep_game)
                    .and_then(|d| d.copy_from.clone());
            }
        }

        // Hold points, each on a frame the unit has of the faction's (copied ones count).
        let mut holds: BTreeMap<String, Holds> = BTreeMap::new();
        for (variant, def) in &f.units {
            if def.hold.is_empty() || vanilla::variant_tag(side, variant).is_none() {
                continue;
            }
            if def.keep_game {
                self.warn(format!(
                    "units.{variant}.hold: keep_game keeps the game's art, whose launchers are drawn in; the hold points are ignored."
                ));
                continue;
            }
            let known = vanilla::frames(side, variant);
            let have = by_variant.get(variant).cloned().unwrap_or_default();
            let h = self.hold_points(
                &format!("units.{variant}"),
                &def.hold,
                &known,
                Some((
                    &have,
                    "the unit has no frame of yours by this name, so the game's is drawn, with its launcher drawn in: the launcher would show twice.",
                )),
            );
            if !h.is_empty() {
                holds.insert(variant.clone(), h);
            }
        }

        // own_size: a unit's frames, and those a unit it dresses wears from it.
        let own = |v: &str| f.units.get(v).is_some_and(|d| d.own_size && !d.keep_game);
        let mut own_frames: BTreeSet<(String, String)> = BTreeSet::new();
        for (variant, frames) in &by_variant {
            if own(variant) {
                for frame in frames.keys() {
                    own_frames.insert((variant.clone(), frame.clone()));
                }
            }
        }

        // Units the faction leaves out wear its base art.
        let base = by_variant.get("base").cloned().unwrap_or_default();
        let mut dressed: Vec<&str> = Vec::new();
        for (variant, _) in vanilla::variants(side) {
            // A unit with a fallback (tank_crew) wears its fallback's frames as it is drawn.
            if *variant == "base"
                || f.units.contains_key(*variant)
                || vanilla::fallback_unit(side, variant).is_some()
            {
                continue;
            }
            let known = vanilla::frames(side, variant);
            let names: Vec<String> = known
                .iter()
                .map(|k| k.to_string())
                .chain(
                    vanilla::HOLD_FRAMES
                        .iter()
                        .filter(|k| known.contains(k))
                        .map(|k| format!("{k}_over")),
                )
                .collect();
            let frames: BTreeMap<String, String> = names
                .iter()
                .map(String::as_str)
                .filter_map(|k| {
                    let p = base.get(k)?;
                    if own("base") {
                        own_frames.insert((variant.to_string(), k.to_string()));
                    }
                    worn.insert((variant.to_string(), k.to_string()), "base".to_string());
                    Some((k.to_string(), p.clone()))
                })
                .collect();
            if !frames.is_empty() {
                dressed.push(variant);
                by_variant.insert(variant.to_string(), frames);
            }
        }
        if !dressed.is_empty() {
            let units = dressed.join(", ");
            self.info(if dressed.len() == 1 {
                format!("units: {units} wears your base art where base has the frame; keep_game = true in [units.<unit>] keeps the game's.")
            } else {
                format!("units: {units} wear your base art where base has the frame; keep_game = true in [units.<unit>] keeps the game's.")
            });
        }

        let mut out = BTreeMap::new();
        for (variant, frames) in by_variant {
            if dressed.contains(&variant.as_str()) {
                if let Some(tag) = vanilla::variant_tag(side, &variant) {
                    out.insert(tag.to_string(), frames);
                }
                continue;
            }
            // The game's frames only: pose and _over frames are extra.
            let total = vanilla::frames(side, &variant).len();
            let missing = vanilla::frames(side, &variant)
                .into_iter()
                .filter(|k| !frames.contains_key(*k))
                .count();
            // A section that only holds variants keeps the unit's own frames as they are.
            let only_looks = f.units.get(&variant).is_some_and(|d| {
                !d.variants.is_empty() && d.folder.is_none() && d.frames.is_empty()
            });
            if frames.is_empty() {
                if !only_looks {
                    self.warn(format!(
                        "units.{variant}: no frames found, so this unit stays vanilla."
                    ));
                }
            } else if missing > 0 {
                let have: BTreeSet<&str> = frames.keys().map(|s| s.as_str()).collect();
                let list: Vec<&str> = vanilla::frames(side, &variant)
                    .into_iter()
                    .filter(|f| !have.contains(f))
                    .collect();
                match vanilla::fallback_unit(side, &variant) {
                    Some(back) => self.info(format!(
                        "units.{variant}: {missing} of {total} frames are drawn as the {back}'s: {}.",
                        list.join(", ")
                    )),
                    None => self.info(format!(
                        "units.{variant}: {missing} of {total} frames keep the vanilla image: {}.",
                        list.join(", ")
                    )),
                }
            }
            if let Some(tag) = vanilla::variant_tag(side, &variant) {
                out.insert(tag.to_string(), frames);
            }
        }
        let own_size: BTreeSet<String> = own_frames
            .into_iter()
            .filter_map(|(variant, frame)| {
                let tag = vanilla::variant_tag(side, &variant)?;
                out.get(tag)
                    .is_some_and(|fr| fr.contains_key(&frame))
                    .then(|| format!("{tag}_{frame}"))
            })
            .collect();
        // A frame worn from another unit is held where that unit's is (a unit left out wears
        // base's, which base may have copied from another).
        let mut worn_holds: Vec<(String, String, ResolvedHold)> = Vec::new();
        for ((variant, frame), from) in &worn {
            let mut from = from;
            for _ in 0..4 {
                if let Some(p) = holds.get(from).and_then(|h| h.get(frame)) {
                    worn_holds.push((variant.clone(), frame.clone(), *p));
                    break;
                }
                match worn.get(&(from.clone(), frame.clone())) {
                    Some(next) if next != from => from = next,
                    _ => break,
                }
            }
        }
        for (variant, frame, p) in worn_holds {
            holds.entry(variant).or_default().entry(frame).or_insert(p);
        }
        // Each worn frame is drawn at the size of the game's frame it was made for (the unit it
        // was worn from), centred in this unit's: the game cuts some units' frames to other sizes.
        let worn_from = worn
            .into_iter()
            .filter_map(|((variant, frame), from)| {
                let tag = vanilla::variant_tag(side, &variant)?;
                let from_tag = vanilla::variant_tag(side, &from)?;
                let name = format!("{tag}_{frame}");
                (from_tag != tag
                    && !own_size.contains(&name)
                    && out.get(tag).is_some_and(|fr| fr.contains_key(&frame)))
                .then(|| (name, format!("{from_tag}_{frame}")))
            })
            .collect();
        let holds = holds
            .into_iter()
            .filter_map(|(variant, h)| Some((vanilla::variant_tag(side, &variant)?.to_string(), h)))
            .collect();
        (out, own_size, worn_from, holds)
    }

    /// `<pose>_bazooka` or `<pose>_bazookaFired` for one of the file's launcher poses, or any of
    /// the unit's frames for one of its weapons' poses, when the unit has that game frame: the
    /// name as the runtime keeps it (the pose as written).
    fn pose_frame(&self, stem: &str, known: &[&str]) -> Option<String> {
        let (pose, frame) = stem.split_once('_')?;
        if let Some(p) = self
            .weapon_poses
            .iter()
            .find(|p| p.eq_ignore_ascii_case(pose))
        {
            if let Some(k) = known.iter().find(|k| k.eq_ignore_ascii_case(frame)) {
                return Some(format!("{p}_{k}"));
            }
        }
        let pose = self.poses.iter().find(|p| p.eq_ignore_ascii_case(pose))?;
        let frame = POSE_FRAMES
            .iter()
            .find(|f| f.eq_ignore_ascii_case(frame) && known.contains(f))?;
        Some(format!("{pose}_{frame}"))
    }

    /// `<frame>_over` for a frame the soldier holds a launcher in (or a launcher round's pose
    /// frame), when the unit has that frame: drawn over the launcher.
    fn over_frame(&self, stem: &str, known: &[&str]) -> Option<String> {
        let cut = stem.len().checked_sub("_over".len())?;
        if !stem.is_char_boundary(cut) || !stem[cut..].eq_ignore_ascii_case("_over") {
            return None;
        }
        let base = &stem[..cut];
        if let Some(k) = vanilla::HOLD_FRAMES
            .iter()
            .find(|k| k.eq_ignore_ascii_case(base) && known.contains(k))
        {
            return Some(format!("{k}_over"));
        }
        self.pose_frame(base, known).map(|p| format!("{p}_over"))
    }

    /// A look's `hold`: frame -> the pixel of its frame file where the launcher's grip goes and
    /// its turn, or false for none. `have`: the frames the look has of its own, and what a hold
    /// on a frame it lacks means.
    fn hold_points(
        &mut self,
        label: &str,
        hold: &BTreeMap<String, HoldValue>,
        known: &[&str],
        have: Option<(&BTreeMap<String, String>, &str)>,
    ) -> Holds {
        let mut out = BTreeMap::new();
        for (frame, v) in hold {
            let name = if let Some(k) = vanilla::HOLD_FRAMES
                .iter()
                .find(|k| k.eq_ignore_ascii_case(frame) && known.contains(k))
            {
                k.to_string()
            } else if let Some(p) = self.pose_frame(frame, known) {
                p
            } else {
                let frames: Vec<&str> = vanilla::HOLD_FRAMES
                    .iter()
                    .copied()
                    .filter(|k| known.contains(k))
                    .collect();
                self.error(format!(
                    "{label}.hold.{frame}: a hold point goes on a frame the soldier holds a launcher in ({}) or a launcher round's pose frame.",
                    frames.join(", ")
                ));
                continue;
            };
            let point = match v {
                HoldValue::Off(false) => ResolvedHold::Off(false),
                HoldValue::Point(p)
                    if (p.len() == 2 || p.len() == 3) && p.iter().all(|n| n.is_finite()) =>
                {
                    ResolvedHold::Point([p[0], p[1], p.get(2).copied().unwrap_or(0.0)])
                }
                _ => {
                    self.error(format!(
                        "{label}.hold.{frame}: [x, y], the pixel of the frame's file where the launcher's grip goes; [x, y, turn] to turn the launcher by turn degrees; or false for none."
                    ));
                    continue;
                }
            };
            if let (Some((have, lacks)), ResolvedHold::Point(_)) = (have, point) {
                if !have.contains_key(&name) {
                    self.warn(format!("{label}.hold.{frame}: {lacks}"));
                }
            }
            out.insert(name, point);
        }
        out
    }

    /// `[launchers.<id>]`: each launcher as held, under the id the runtime knows it by.
    fn launchers(&mut self, f: &FactionFile) -> BTreeMap<String, ResolvedLauncher> {
        let mut out = BTreeMap::new();
        let rounds: Vec<&str> = f
            .ordnance
            .iter()
            .filter(|o| o.kind.as_deref() == Some("launcher"))
            .map(|o| o.id.as_str())
            .collect();
        for (id, def) in &f.launchers {
            let label = format!("launchers.{id}");
            let key = if vanilla::GAME_LAUNCHERS.contains(&id.as_str()) {
                id.clone()
            } else if rounds.contains(&id.as_str()) {
                format!("{}:{id}", f.id)
            } else {
                let theirs = if rounds.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", or one of the file's launcher rounds: {}",
                        rounds.join(", ")
                    )
                };
                self.error(format!(
                    "{label}: \"{id}\" is not a launcher. The game's are {}{theirs}.",
                    vanilla::GAME_LAUNCHERS.join(", ")
                ));
                continue;
            };
            let Some(image) = self.file(&format!("{label}.image"), &def.image, vanilla::IMAGE_EXTS)
            else {
                continue;
            };
            let fired = def
                .fired
                .as_ref()
                .and_then(|r| self.file(&format!("{label}.fired"), r, vanilla::IMAGE_EXTS));
            let grip = match &def.grip {
                None => None,
                Some(g) if g.len() == 2 && g.iter().all(|n| n.is_finite()) => Some([g[0], g[1]]),
                Some(_) => {
                    self.error(format!(
                        "{label}.grip: [x, y], the pixel of the image held at the frame's hold point."
                    ));
                    None
                }
            };
            out.insert(key, ResolvedLauncher { image, fired, grip });
        }
        let held = has_hold(f);
        if !out.is_empty() && !held {
            self.info(
                "launchers: no frame has a hold point, so no launcher is drawn; give each frame drawn without its launcher a hold in [units.<unit>]."
                    .to_string(),
            );
        } else if f.launchers.is_empty() && held {
            self.warn(
                "hold: frames have hold points but there is no [launchers.<id>], so nothing is drawn at them."
                    .to_string(),
            );
        }
        out
    }

    /// A folder of frames and single frames, by the frame names `known` lists (`owner` ends the
    /// message for a name it lacks: "is not a frame <owner>").
    fn art_frames(
        &mut self,
        label: &str,
        folder: Option<&str>,
        frames: &BTreeMap<String, String>,
        known: &[&str],
        owner: &str,
    ) -> BTreeMap<String, String> {
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        if let Some(folder) = folder {
            if let Some(dir) = self.folder(&format!("{label}.folder"), folder) {
                let mut ignored: Vec<String> = Vec::new();
                for (name, path) in self.list_dir(&dir) {
                    if !vanilla::IMAGE_EXTS.contains(&ext_of(&name).as_str()) {
                        continue;
                    }
                    let stem = stem_of(&name);
                    match known
                        .iter()
                        .chain(vanilla::EXTRA_FRAMES)
                        .find(|k| k.eq_ignore_ascii_case(stem))
                    {
                        Some(frame) => {
                            out.insert(frame.to_string(), path);
                        }
                        None => match self
                            .pose_frame(stem, known)
                            .or_else(|| self.over_frame(stem, known))
                        {
                            Some(frame) => {
                                out.insert(frame, path);
                            }
                            None => ignored.push(name),
                        },
                    }
                }
                if !ignored.is_empty() {
                    self.warn(format!(
                        "{label}: these files don't match a frame and are ignored: {}.",
                        ignored.join(", ")
                    ));
                }
            }
        }
        for (frame, raw) in frames {
            if !known.contains(&frame.as_str())
                && !vanilla::EXTRA_FRAMES.contains(&frame.as_str())
                && self.pose_frame(frame, known).as_deref() != Some(frame.as_str())
                && self.over_frame(frame, known).as_deref() != Some(frame.as_str())
            {
                self.error(format!(
                    "{label}.frames: \"{frame}\" is not a frame {owner}."
                ));
                continue;
            }
            if let Some(path) =
                self.file(&format!("{label}.frames.{frame}"), raw, vanilla::IMAGE_EXTS)
            {
                out.insert(frame.clone(), path);
            }
        }
        out
    }

    /// `[[units.<unit>.variants]]`: each unit's other looks, and the game tags drawn with them.
    fn unit_art(&mut self, f: &FactionFile, side: Side) -> Vec<ResolvedUnitArt> {
        let mut out = Vec::new();
        for (unit, def) in &f.units {
            // An unknown unit is reported with its frames.
            let Some(tag) = vanilla::variant_tag(side, unit) else {
                continue;
            };
            if def.variants.is_empty() {
                if def.weight.is_some() {
                    self.warn(format!(
                        "units.{unit}.weight: how often the unit comes as itself among its variants; it has none, so this does nothing."
                    ));
                }
                continue;
            }
            if def.weight.is_some_and(|w| w.is_nan() || w < 0.0) {
                self.error(format!("units.{unit}.weight: no less than 0."));
                continue;
            }
            let known = vanilla::frames(side, unit);
            let mut seen: BTreeSet<String> = BTreeSet::new();
            let mut variants = Vec::new();
            for (i, v) in def.variants.iter().enumerate() {
                let label = if v.id.trim().is_empty() {
                    format!("units.{unit}.variants[{}]", i + 1)
                } else {
                    format!("units.{unit}.variants.{}", v.id)
                };
                if v.id.is_empty() || !v.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    self.error(format!(
                        "{label}.id: a name of letters, digits and _ (it is kept in the save)."
                    ));
                    continue;
                }
                if !seen.insert(v.id.clone()) {
                    self.error(format!(
                        "{label}: two variants of units.{unit} have this id."
                    ));
                    continue;
                }
                let weight = v.weight.unwrap_or(1.0);
                if weight.is_nan() || weight < 0.0 {
                    self.error(format!("{label}.weight: no less than 0."));
                    continue;
                }
                let r#where = match &v.r#where {
                    Some(w) => {
                        let mut diags = Vec::new();
                        let r = campaign::resolve_where(&format!("{label}.where"), w, &mut diags);
                        for d in diags {
                            self.report(d);
                        }
                        match r {
                            Some(w) => Some(w),
                            None => continue,
                        }
                    }
                    None => None,
                };
                let frames = self.art_frames(
                    &label,
                    v.folder.as_deref(),
                    &v.frames,
                    &known,
                    "this unit has",
                );
                if frames.is_empty() {
                    self.warn(format!(
                        "{label}: no frames found, so it looks like the unit itself."
                    ));
                } else if known.iter().any(|k| !frames.contains_key(*k)) {
                    let missing: Vec<&str> = known
                        .iter()
                        .copied()
                        .filter(|k| !frames.contains_key(*k))
                        .collect();
                    self.info(format!(
                        "{label}: {} of {} frames are the unit's own: {}.",
                        missing.len(),
                        known.len(),
                        missing.join(", ")
                    ));
                }
                let hold = self.hold_points(
                    &label,
                    &v.hold,
                    &known,
                    Some((
                        &frames,
                        "the variant has no frame by this name, so the unit's is drawn, held where the unit's is; this does nothing.",
                    )),
                );
                variants.push(ResolvedUnitVariant {
                    id: v.id.clone(),
                    weight,
                    frames,
                    r#where,
                    hold,
                });
            }
            if variants.is_empty() {
                continue;
            }
            // The units left out that wear this unit's art wear its variants too.
            let tags = wearer_tags(f, side, unit, tag);
            out.push(ResolvedUnitArt {
                unit: unit.clone(),
                tags,
                weight: def.weight,
                variants,
            });
        }
        out
    }

    /// `[classes.<slot>] folder` and `frames`: each class's look, by any unit's frame names;
    /// with `units`, the unit tags it is drawn on.
    #[allow(clippy::type_complexity)]
    fn class_looks(
        &mut self,
        f: &FactionFile,
        side: Side,
    ) -> (
        BTreeMap<String, BTreeMap<String, String>>,
        BTreeMap<String, Vec<String>>,
        BTreeMap<String, Holds>,
    ) {
        let mut out = BTreeMap::new();
        let mut on_units = BTreeMap::new();
        let mut holds = BTreeMap::new();
        // Classes are the Allied side's; [classes] on the Axis is reported with the classes.
        if side == Side::Axis {
            return (out, on_units, holds);
        }
        let mut known: Vec<&str> = Vec::new();
        for (unit, _) in vanilla::variants(side) {
            for k in vanilla::frames(side, unit) {
                if !known.contains(&k) {
                    known.push(k);
                }
            }
        }
        for (spec, def) in &f.classes {
            if def.folder.is_none() && def.frames.is_empty() {
                if def.units.is_some() {
                    self.warn(format!(
                        "classes.{spec}.units: the units the class's look is drawn on; it has no folder or frames, so this does nothing."
                    ));
                }
                if def.own_size {
                    self.warn(format!(
                        "classes.{spec}.own_size: draws the frames of the class's look at their files' size; it has no folder or frames, so this does nothing."
                    ));
                }
                if !def.hold.is_empty() {
                    self.warn(format!(
                        "classes.{spec}.hold: hold points of the class's look; it has no folder or frames, so its soldiers are held where their unit's frames say."
                    ));
                }
                continue;
            }
            if !vanilla::SPECS.iter().any(|(s, _)| s == spec) {
                continue;
            }
            let label = format!("classes.{spec}");
            let mut tags: Vec<String> = Vec::new();
            if let Some(units) = &def.units {
                if units.is_empty() {
                    self.error(format!(
                        "{label}.units: empty, so the look is drawn on nobody; leave it out for every unit."
                    ));
                    continue;
                }
                let mut bad = false;
                for unit in units {
                    let Some(tag) = vanilla::variant_tag(side, unit) else {
                        let names: Vec<&str> =
                            vanilla::variants(side).iter().map(|(u, _)| *u).collect();
                        self.error(format!(
                            "{label}.units: \"{unit}\" is not a unit of this side ({}).",
                            names.join(", ")
                        ));
                        bad = true;
                        continue;
                    };
                    for t in wearer_tags(f, side, unit, tag) {
                        if !tags.contains(&t) {
                            tags.push(t);
                        }
                    }
                }
                if bad {
                    continue;
                }
            }
            let frames = self.art_frames(
                &label,
                def.folder.as_deref(),
                &def.frames,
                &known,
                "a soldier has",
            );
            if frames.is_empty() {
                self.warn(format!(
                    "{label}: no frames found, so the class has no look of its own."
                ));
                continue;
            }
            let hold = self.hold_points(
                &label,
                &def.hold,
                &known,
                Some((
                    &frames,
                    "the look has no frame by this name, so the soldier's own is drawn, held where his own is; this does nothing.",
                )),
            );
            if !hold.is_empty() {
                holds.insert(spec.clone(), hold);
            }
            out.insert(spec.clone(), frames);
            if !tags.is_empty() {
                on_units.insert(spec.clone(), tags);
            }
        }
        (out, on_units, holds)
    }

    /// Each weapon with its squad UI text and the loot pools it joins.
    fn weapons(&mut self, f: &FactionFile) -> Vec<(ResolvedWeapon, Option<String>, Vec<String>)> {
        let kinds = self.weapon_kinds(f);
        let mut out = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for (i, w) in f.weapons.iter().enumerate() {
            let label = match (&w.reskin, &w.tag) {
                (Some(t), _) | (None, Some(t)) => format!("weapons[{i}] ({t})"),
                _ => format!("weapons[{i}]"),
            };
            let (tag, mode, based_on) = match (&w.reskin, &w.tag) {
                (Some(_), Some(_)) => {
                    self.error(format!("{label}: use either reskin or tag, not both."));
                    continue;
                }
                (None, None) => {
                    self.error(format!(
                        "{label}: needs reskin = \"<vanilla tag>\" or tag = \"<new tag>\" with based_on."
                    ));
                    continue;
                }
                (Some(r), None) => {
                    if !vanilla::is_weapon(r) {
                        self.error(format!("{label}: \"{r}\" is not a vanilla weapon tag."));
                        continue;
                    }
                    if w.based_on.is_some() {
                        self.error(format!("{label}: based_on only applies to new weapons."));
                    }
                    if w.loot_side.is_some() || !w.pools.is_empty() {
                        self.error(format!(
                            "{label}: loot_side and pools only apply to new weapons; a reskin keeps its vanilla loot pools."
                        ));
                    }
                    (r.clone(), "reskin", None)
                }
                (None, Some(t)) => {
                    if !is_tag(t) {
                        self.error(format!(
                            "{label}: tag must use only letters, digits and underscores."
                        ));
                        continue;
                    }
                    if vanilla::is_weapon(t) {
                        self.error(format!(
                            "{label}: \"{t}\" is already a vanilla weapon; use reskin = \"{t}\" to change it."
                        ));
                        continue;
                    }
                    let Some(b) = &w.based_on else {
                        self.error(format!(
                            "{label}: a new weapon needs based_on = \"<vanilla tag>\"."
                        ));
                        continue;
                    };
                    if !vanilla::is_weapon(b) {
                        self.error(format!(
                            "{label}: based_on \"{b}\" is not a vanilla weapon tag."
                        ));
                        continue;
                    }
                    (t.clone(), "new", Some(b.clone()))
                }
            };
            if !seen.insert(tag.clone()) {
                self.error(format!("{label}: \"{tag}\" is defined more than once."));
                continue;
            }
            let top = w
                .top_sprite
                .as_ref()
                .and_then(|p| self.file(&format!("{label}.top_sprite"), p, vanilla::IMAGE_EXTS));
            let side_img = w
                .side_sprite
                .as_ref()
                .and_then(|p| self.file(&format!("{label}.side_sprite"), p, vanilla::IMAGE_EXTS));
            if mode == "new" && (w.top_sprite.is_none() || w.side_sprite.is_none()) {
                self.warn(format!(
                    "{label}: without top_sprite and side_sprite it uses the sprites of {}.",
                    based_on.as_deref().unwrap_or("its base weapon")
                ));
            }
            // A bare name (`springfieldSound`) reuses a game sound; anything with a slash or
            // a dot is the faction's own file or numbered set.
            let (sounds, sound_name) = match &w.sound {
                Some(s) if is_identifier(s) && !self.root.join(s).is_dir() => {
                    self.weapon_sound_name(&label, f, s);
                    (Vec::new(), Some(s.clone()))
                }
                Some(s) => (
                    self.numbered(&format!("{label}.sound"), s, vanilla::AUDIO_EXTS),
                    None,
                ),
                None => (Vec::new(), None),
            };
            if w.sound_most.is_some_and(|n| n < 1) {
                self.error(format!(
                    "{label}.sound_most: how many of its shots are heard at once, a whole number from 1."
                ));
            } else if w.sound_most.is_some() && w.sound.is_none() {
                self.error(format!(
                    "{label}.sound_most: it counts the weapon's own sound; write its sound too."
                ));
            }
            let (mag_name, mag_file) = match &w.mag_sprite {
                Some(m) if m.contains('/') || m.contains('\\') || m.contains('.') => (
                    None,
                    self.file(&format!("{label}.mag_sprite"), m, vanilla::IMAGE_EXTS),
                ),
                Some(m) if is_identifier(m) => {
                    if !vanilla::is_magazine(m) && !f.sprites.contains_key(m) {
                        self.warn(format!(
                            "{label}.mag_sprite: \"{m}\" is not one of the game's magazines and not in [sprites]. If the game has no sprite of that name, the weapon keeps its base magazine."
                        ));
                    }
                    (Some(m.clone()), None)
                }
                Some(m) => {
                    self.error(format!(
                        "{label}.mag_sprite: \"{m}\" is neither a game sprite name nor an image file."
                    ));
                    (None, None)
                }
                None => (None, None),
            };
            let stats = w.stats.clone().unwrap_or_default();
            self.check_stats(&label, &stats);

            let mut pools: Vec<String> = Vec::new();
            match w.loot_side {
                Some(LootSide::Allied) => pools.push("allied".into()),
                Some(LootSide::Axis) => pools.push("axis".into()),
                _ => {}
            }
            for p in &w.pools {
                if !vanilla::is_pool(p) {
                    self.error(format!("{label}.pools: \"{p}\" is not a weapon pool."));
                } else if !pools.contains(p) {
                    pools.push(p.clone());
                }
            }
            let loot_held = match w.loot_side {
                Some(LootSide::Allied) => self.held.contains(&Side::Allied),
                Some(LootSide::Axis) => self.held.contains(&Side::Axis),
                _ => true,
            };
            if mode == "new" && !loot_held {
                self.info(format!(
                    "{label}: loot_side puts this weapon in the other side's loot."
                ));
            }

            // An AT rifle by its stats' class, or by the game weapon it is or copies.
            let at_rifle = stats.class.as_deref().map_or_else(
                || vanilla::AT_RIFLES.contains(&based_on.as_deref().unwrap_or(&tag)),
                |c| c == "atRifle",
            );
            let behaviour = self.weapon_behaviour(&label, f, w, &kinds, &tag, at_rifle);
            let replaces_pickup = match &w.replaces_pickup {
                Some(p) if !vanilla::AT_RIFLES.contains(&p.as_str()) => {
                    self.error(format!(
                        "{label}.replaces_pickup: \"{p}\" is not one of the game's pick-up AT rifles ({}).",
                        vanilla::AT_RIFLES.join(", ")
                    ));
                    None
                }
                Some(p) if mode != "new" => {
                    self.error(format!(
                        "{label}: replaces_pickup is for a new weapon; a reskin of {p} changes the pick-up already."
                    ));
                    None
                }
                Some(p) => {
                    if behaviour.ammo == Some(AmmoMode::Magazine)
                        && behaviour.when_empty == Some(WhenEmpty::Reload)
                    {
                        self.warn(format!(
                            "{label}: a pick-up on a magazine that reloads is never put down: the soldier keeps it instead of his own gun. when_empty = \"switch_back\" gives his gun back when the magazine is empty."
                        ));
                    }
                    Some(p.clone())
                }
                None => None,
            };
            let text = w.description.clone().or_else(|| w.name.clone());
            out.push((
                ResolvedWeapon {
                    tag,
                    name: w.name.clone(),
                    mode: mode.to_string(),
                    based_on,
                    top,
                    side: side_img,
                    sounds,
                    sound_name,
                    sound_most: w.sound_most,
                    mag_name,
                    mag_file,
                    stats,
                    kind: w.kind.clone().filter(|k| kinds.contains_key(k)),
                    behaviour,
                    replaces_pickup,
                },
                text,
                pools,
            ));
        }
        out
    }

    /// `[weapon_kinds]`: each kind's properties, over those of the game weapon it is `like`.
    fn weapon_kinds(&mut self, f: &FactionFile) -> BTreeMap<String, WeaponBehaviour> {
        let mut out = BTreeMap::new();
        for (id, k) in &f.weapon_kinds {
            let label = format!("weapon_kinds.{id}");
            if !is_tag(id) {
                self.error(format!(
                    "{label}: a kind's name uses only letters, digits and underscores."
                ));
                continue;
            }
            let base = match &k.like {
                Some(t) if vanilla::is_weapon(t) => vanilla::game_behaviour(t),
                Some(t) => {
                    self.error(format!("{label}.like: \"{t}\" is not a game weapon tag."));
                    continue;
                }
                None => WeaponBehaviour::default(),
            };
            let mut own = k.own_behaviour();
            own.when_empty = own.when_empty.or(own.ammo.map(AmmoMode::when_empty));
            if k.like.is_none() && own.is_empty() {
                self.warn(format!("{label}: sets nothing."));
            }
            self.check_reveal_chance(&label, own.reveal_chance);
            let mut kind = base.overlay(&own);
            self.check_era_keys(&label, &own, &kind);
            if let Some(r) = kind.buff.clone() {
                kind.buff = self
                    .buff_ref(&label, &r, &format!("kind_{id}"))
                    .map(BuffRef::Name);
            }
            if own.reveal_chance.is_some() && kind.suppressed != Some(true) {
                self.info(format!(
                    "{label}: the kind is not suppressed, so its reveal_chance only applies to its weapons that set suppressed = true."
                ));
            }
            out.insert(id.clone(), kind);
        }
        for id in out.keys() {
            if !f
                .weapons
                .iter()
                .any(|w| w.kind.as_deref() == Some(id.as_str()))
            {
                self.warn(format!("weapon_kinds.{id}: no weapon uses it."));
            }
        }
        out
    }

    /// A weapon's behaviour: its kind's, then its own keys on top, checked against its class.
    fn weapon_behaviour(
        &mut self,
        label: &str,
        f: &FactionFile,
        w: &WeaponDef,
        kinds: &BTreeMap<String, WeaponBehaviour>,
        tag: &str,
        at_rifle: bool,
    ) -> WeaponBehaviour {
        let from_kind = match &w.kind {
            Some(k) => match kinds.get(k) {
                Some(b) => b.clone(),
                None => {
                    // A kind that is there but failed its own check was reported already.
                    if !f.weapon_kinds.contains_key(k) {
                        self.error(format!(
                            "{label}.kind: there is no [weapon_kinds.{k}] in this faction."
                        ));
                    }
                    WeaponBehaviour::default()
                }
            },
            None => WeaponBehaviour::default(),
        };
        self.check_reveal_chance(label, w.reveal_chance);
        let mut own = w.own_behaviour();
        own.when_empty = own.when_empty.or(own.ammo.map(AmmoMode::when_empty));
        let mut b = from_kind.overlay(&own);
        if b.changes_ammo() {
            // Both are always handed on together: the game's code decides them as a pair.
            let ammo = b.ammo.unwrap_or(match b.when_empty {
                Some(WhenEmpty::Reload) => AmmoMode::Magazine,
                _ if at_rifle => AmmoMode::Charges,
                _ => AmmoMode::Magazine,
            });
            let when_empty = b.when_empty.unwrap_or(ammo.when_empty());
            if ammo == AmmoMode::Charges && !at_rifle {
                self.error(format!(
                    "{label}: ammo = \"charges\" fires from the AT rifle shots a soldier gets with an AT rifle he picks up; a weapon that isn't an AT rifle (class \"atRifle\") would never fire. Use \"magazine\"."
                ));
            }
            if ammo == AmmoMode::Charges && when_empty == WhenEmpty::Reload {
                self.error(format!(
                    "{label}: a weapon on ammo = \"charges\" can't reload; its when_empty is \"switch_back\"."
                ));
            }
            if ammo == AmmoMode::Magazine && when_empty == WhenEmpty::SwitchBack && !at_rifle {
                self.warn(format!(
                    "{label}: when_empty = \"switch_back\" goes back to the gun a soldier had before he picked up an AT rifle; this weapon is not one, so its soldiers reload it."
                ));
            }
            b.ammo = Some(ammo);
            b.when_empty = Some(when_empty);
        }
        if b.reveal_chance.is_some() && b.suppressed != Some(true) && tag != "stenMKVI" {
            // A kind's chance on a weapon that turns suppressed off just goes.
            if w.reveal_chance.is_some() {
                self.warn(format!(
                    "{label}: reveal_chance only applies to a suppressed weapon; it is left out."
                ));
            }
            b.reveal_chance = None;
        }
        if let Some(v) = b.vehicle_burst.clone() {
            // Handed on as the name createExplosion knows, or "none".
            let known = if v == "none" {
                Some(v.clone())
            } else if let Some(game) = vanilla::game_explosion(&v) {
                Some(game.to_string())
            } else if f.explosions.iter().any(|e| e.id == v) {
                // The faction's explosions are registered under the faction's id.
                Some(format!("{}:{v}", f.id))
            } else if v.contains(':') {
                self.warn(format!(
                    "{label}.vehicle_burst: \"{v}\" is not in this file; it has to be one another mod or a mod's Lua registers, or the game makes a small explosion."
                ));
                Some(v.clone())
            } else {
                None
            };
            match known {
                Some(k) => b.vehicle_burst = Some(k),
                None => {
                    self.error(format!(
                        "{label}.vehicle_burst: \"{v}\" is not one of the game's explosions ({}), an [[explosions]] id of this faction, or \"none\".",
                        vanilla::explosion_names()
                    ));
                    b.vehicle_burst = None;
                }
            }
        }
        if b.fires_chance.is_some_and(|c| !(0.0..=100.0).contains(&c)) {
            self.error(format!("{label}.fires_chance must be 0 to 100."));
            b.fires_chance = None;
        }
        if b.fires_ammo.is_some_and(|n| n < 1) {
            self.error(format!("{label}.fires_ammo must be at least 1."));
            b.fires_ammo = None;
        }
        if b.fires.is_none() && (b.fires_chance.is_some() || b.fires_ammo.is_some()) {
            self.warn(format!(
                "{label}: fires_chance and fires_ammo only apply with fires = \"<ordnance id>\"; they are left out."
            ));
            b.fires_chance = None;
            b.fires_ammo = None;
        }
        if let Some(id) = b.fires.clone() {
            match f.ordnance.iter().find(|o| o.id == id) {
                Some(o) if o.kind.as_deref().is_some_and(|k| !matches!(k, "thrown" | "rifle" | "launcher")) => {
                    self.error(format!(
                        "{label}.fires: [[ordnance]] {id} is kind = \"{}\"; a weapon fires a thrown one (lobbed; impact = true makes it go off where it lands), a rifle one or a launcher one (both fly flat, as a rifle grenade).",
                        o.kind.as_deref().unwrap_or_default()
                    ));
                    b.fires = None;
                }
                // The faction's ordnance is registered under the faction's id.
                Some(_) => b.fires = Some(format!("{}:{id}", f.id)),
                None => self.warn(format!(
                    "{label}.fires: \"{id}\" is not an [[ordnance]] id of this faction; it has to be one a mod's Lua registers, or the weapon fires bullets."
                )),
            }
        }
        if let Some(r) = b.buff.clone() {
            b.buff = self
                .buff_ref(label, &r, &format!("weapon_{tag}"))
                .map(BuffRef::Name);
        }
        if let Some(d) = b.melee_damage {
            if !self.dice_ok(&format!("{label}.melee_damage"), d, true) {
                b.melee_damage = None;
            }
        }
        for (key, v) in [
            ("melee_skill", b.melee_skill),
            ("melee_defense", b.melee_defense),
        ] {
            if let Some(n) = v.filter(|n| !(-100.0..=100.0).contains(n)) {
                self.warn(format!(
                    "{label}.{key} = {n}: hand-to-hand rolls are out of 100, so this always or never wins."
                ));
            }
        }
        if let Some(map) = b.vehicle_damage.clone() {
            let mut kept = BTreeMap::new();
            for (key, d) in map {
                if !self.vehicle_key_ok(&format!("{label}.vehicle_damage"), &key, false) {
                    continue;
                }
                if self.dice_ok(&format!("{label}.vehicle_damage.{key}"), d, false) {
                    kept.insert(key, d);
                }
            }
            b.vehicle_damage = (!kept.is_empty()).then_some(kept);
        }
        self.check_era_keys(label, &w.own_behaviour(), &b);
        if let Some(p) = &b.pose {
            if !self.pose_ok(label, p) {
                b.pose = None;
            }
        }
        b
    }

    /// A `vehicle_damage` key: an armour level, a game vehicle's tag or a vehicle variant's id
    /// (a tag the faction doesn't know is a warning: another mod's variant). False, with an
    /// error, for a key that can't be one. `default` is the caller's.
    fn vehicle_key_ok(&mut self, at: &str, key: &str, default: bool) -> bool {
        let armour = key
            .strip_prefix("armor_")
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
        let vehicle = vanilla::vehicles(Side::Allied).contains(&key)
            || vanilla::vehicles(Side::Axis).contains(&key);
        if armour || vehicle || self.variant_ids.contains(key) {
            return true;
        }
        if !is_tag(key) || key.starts_with("armor_") {
            let tail = if default {
                ", a vehicle variant's id or default"
            } else {
                " or a vehicle variant's id"
            };
            self.error(format!(
                "{at}.{key}: a key is an armour level (armor_0, armor_1, armor_2), a game vehicle's tag (sherman, puma, ...){tail}."
            ));
            return false;
        }
        self.warn(format!(
            "{at}.{key}: not an armour level, a game vehicle or one of this faction's vehicle variants; it has to be a variant another mod adds."
        ));
        true
    }

    /// `[conditions]`: the game's changed by name, new ones with a title; icons as files, buffs
    /// as any buff a faction names, ordnance as the faction's called-in kinds (or a mod's, by
    /// full id). Battle conditions are the Campaign's, the Allied side's.
    fn conditions(
        &mut self,
        f: &FactionFile,
        side: Side,
        ordnance: &[ResolvedOrdnance],
    ) -> BTreeMap<String, ResolvedCondition> {
        let mut out = BTreeMap::new();
        if !f.conditions.is_empty() && side == Side::Axis && !self.held.contains(&Side::Allied) {
            self.warn("conditions: battle conditions are drawn for the Allied player's Campaign; an Axis faction's are never used.");
        }
        for (key, def) in &f.conditions {
            let label = format!("conditions.{key}");
            let mut diags = Vec::new();
            let r = resolve_condition(&label, key, def, &mut diags);
            for d in diags {
                self.report(d);
            }
            let Some(mut r) = r else { continue };
            for name in &def.not_with {
                if let Some(d) = not_with_name(&label, name, &f.conditions) {
                    self.report(d);
                }
            }
            r.not_with = def
                .not_with
                .iter()
                .map(|n| not_with_full(&f.id, n))
                .collect();
            if let Some(icon) = &def.icon {
                r.icon = self.file(&format!("{label}.icon"), icon, vanilla::IMAGE_EXTS);
            }
            let globals: Vec<String> = r.sprites.keys().cloned().collect();
            for g in globals {
                let raw = r.sprites[&g].file.clone();
                match self.file(&format!("{label}.sprites.{g}"), &raw, vanilla::IMAGE_EXTS) {
                    Some(p) => {
                        if let Some(s) = r.sprites.get_mut(&g) {
                            s.file = p;
                        }
                    }
                    None => {
                        r.sprites.remove(&g);
                    }
                }
            }
            self.place_files(&label, &mut r.place, &format!("condition_{key}"));
            if let Some(ObjectiveTarget::Object(p)) =
                r.objective.as_mut().and_then(|o| o.target.as_mut())
            {
                self.place_file_entry(
                    &format!("{label}.objective.target"),
                    p,
                    &format!("condition_{key}_objective"),
                );
            }
            for (s, b) in &def.buffs {
                if let Some(name) = self.buff_ref(
                    &format!("{label}.buffs.{s}"),
                    b,
                    &format!("condition_{key}_{s}"),
                ) {
                    r.buffs.insert(s.clone(), name);
                }
            }
            let mut bad = false;
            for (i, o) in r.ordnance.iter_mut().enumerate() {
                let full = format!("{}:{}", f.id, o.id);
                match ordnance.iter().find(|g| g.id == full) {
                    Some(g)
                        if ["artillery", "airstrike", "drop", "loiter", "lands"]
                            .contains(&g.kind.as_str())
                            || g.guided.is_some() =>
                    {
                        o.id = full;
                    }
                    Some(g) => {
                        self.error(format!(
                            "{label}.ordnance[{i}]: \"{}\" is a {} ordnance; a condition calls in artillery, an air strike, a drop, a drone or an aircraft, or fires a guided round.",
                            o.id, g.kind
                        ));
                        bad = true;
                    }
                    None if o.id.contains(':') => {
                        self.warn(format!(
                            "{label}.ordnance[{i}]: \"{}\" is not this faction's; it has to be one a mod's Lua registers.",
                            o.id
                        ));
                    }
                    None => {
                        self.error(format!(
                            "{label}.ordnance[{i}]: \"{}\" is not one of this faction's [[ordnance]] ids.",
                            o.id
                        ));
                        bad = true;
                    }
                }
            }
            if bad {
                continue;
            }
            out.insert(key.clone(), r);
        }
        let always = campaign::check_always(
            "conditions",
            out.iter()
                .filter_map(|(k, r)| r.r#where.as_ref().map(|w| (k.as_str(), w))),
        );
        for d in always {
            self.report(d);
        }
        out
    }

    /// `[[waves]]`: the enemy's soldiers and vehicles. Waves are the Axis side's.
    fn waves(
        &mut self,
        f: &FactionFile,
        side: Side,
        known: &BTreeSet<String>,
    ) -> Vec<ResolvedWave> {
        if f.waves.is_empty() {
            return Vec::new();
        }
        if side == Side::Allied && !self.held.contains(&Side::Axis) {
            self.warn(
                "waves: the enemy's waves are the Axis side's; an Allied faction's are never used.",
            );
        }
        let mut diags = Vec::new();
        let r = waves::resolve_waves("waves", &f.waves, Some(known), &mut diags);
        waves::check_wave_places(&f.waves, &mut diags);
        for d in diags {
            self.report(d);
        }
        r.unwrap_or_default()
    }

    /// `[resources]`, checked: the ones without an error.
    fn resources(&mut self, f: &FactionFile) -> BTreeMap<String, ResourceDef> {
        if f.resources.is_empty() {
            return BTreeMap::new();
        }
        let mut diags = Vec::new();
        let out = resources::check_resources("resources", &f.resources, &mut diags);
        for d in diags {
            self.report(d);
        }
        out
    }

    /// `[bodies]`, checked.
    fn bodies(&mut self, f: &FactionFile) -> BTreeMap<String, bodies::BodyDef> {
        let mut diags = Vec::new();
        let out = bodies::check_bodies("bodies", &f.bodies, &mut diags);
        for d in diags {
            self.report(d);
        }
        out
    }

    /// `[soldiers]`, checked.
    fn soldiers(&mut self, f: &FactionFile) -> BTreeMap<String, soldiers::SoldierDef> {
        let mut diags = Vec::new();
        let out = soldiers::check_soldiers(
            "soldiers",
            &f.soldiers,
            &|g| f.weapons.iter().any(|w| w.tag.as_deref() == Some(g)),
            &mut diags,
        );
        for d in diags {
            self.report(d);
        }
        out
    }

    /// Costs (skills, weapons, abilities) and drains (buffs), checked against `[resources]`:
    /// each of the faction's own named `<faction id>:<key>`, as `QM.Resources` keeps it.
    fn costs(
        &mut self,
        f: &FactionFile,
        own: &BTreeMap<String, ResourceDef>,
        skills: &mut [ResolvedSkill],
        abilities: &mut BTreeMap<String, ResolvedAbility>,
        buffs: &mut BTreeMap<String, ResolvedBuff>,
        weapons: &mut [ResolvedWeapon],
    ) {
        use resources::{check_cost, CostOn};
        let id = f.id.clone();
        let mut diags = Vec::new();
        let mut fix = |at: String, cost: &mut Option<BTreeMap<String, f64>>, on: CostOn| {
            if let Some(c) = cost.as_ref() {
                let kept = check_cost(&at, c, on, own, Some(&id), &mut diags);
                *cost = (!kept.is_empty()).then_some(kept);
            }
        };
        for s in skills.iter_mut() {
            fix(
                format!("skills (class {}, slot {}).cost", s.class, s.slot),
                &mut s.cost,
                CostOn::Soldier,
            );
        }
        let mut shared = Vec::new();
        let mut fix_shared = |at: String, cost: &mut Option<BTreeMap<String, f64>>, on: CostOn| {
            if let Some(c) = cost.as_ref() {
                let kept = check_cost(&at, c, on, own, Some(&id), &mut shared);
                *cost = (!kept.is_empty()).then_some(kept);
            }
        };
        for (key, a) in abilities.iter_mut() {
            fix_shared(
                format!("abilities.{key}.cost"),
                &mut a.cost,
                CostOn::Commander,
            );
        }
        for (key, b) in buffs.iter_mut() {
            fix_shared(
                format!("buffs ({key}).drain"),
                &mut b.drain,
                CostOn::Soldier,
            );
        }
        for w in weapons.iter_mut() {
            fix_shared(
                format!("weapons ({}).cost", w.tag),
                &mut w.behaviour.cost,
                CostOn::Soldier,
            );
        }
        for d in diags {
            self.report(d);
        }
        self.shared(|c| {
            for d in shared {
                c.report(d);
            }
        });
    }

    /// `[[civilians]]`: people of neither side, with their frames' files.
    fn civilians(&mut self, f: &FactionFile) -> Vec<ResolvedCivilians> {
        if f.civilians.is_empty() {
            return Vec::new();
        }
        let root = self.root.to_path_buf();
        let exists = |rel: &str| root.join(rel).is_file();
        let mut diags = Vec::new();
        let r = civilians::resolve_civilians("civilians", &f.civilians, &exists, &mut diags);
        for d in diags {
            self.report(d);
        }
        r.unwrap_or_default()
    }

    /// `[campaign]`: the Campaign's maps, with image files. The Campaign is the Allied player's.
    fn campaign(&mut self, f: &FactionFile, side: Side) -> Option<ResolvedCampaign> {
        let def = f.campaign.as_ref()?;
        if side == Side::Axis && !self.held.contains(&Side::Allied) {
            self.warn("campaign: the Campaign's maps are the Allied player's; an Axis faction's are never used.");
        }
        // The mod's own map types (its qm.toml's [map_types]) are known by name.
        let own: Vec<String> = std::fs::read_to_string(self.root.join("qm.toml"))
            .ok()
            .and_then(|t| t.trim_start_matches('\u{feff}').parse::<toml::Table>().ok())
            .and_then(|t| t.get("map_types").and_then(|v| v.as_table()).cloned())
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default();
        let mut diags = Vec::new();
        let r = campaign::resolve_campaign("campaign", def, None, &own, &mut diags);
        for d in diags {
            self.report(d);
        }
        let Some(mut r) = r else {
            // The image files are checked too, so every problem shows at once.
            for (i, m) in def.maps.iter().enumerate() {
                for (g, s) in &m.sprites {
                    if let Some(raw) = s.file() {
                        let _ = self.file(
                            &format!("campaign.maps[{i}].sprites.{g}"),
                            raw,
                            vanilla::IMAGE_EXTS,
                        );
                    }
                }
            }
            return None;
        };
        for (i, m) in r.maps.iter_mut().enumerate() {
            let globals: Vec<String> = m.sprites.keys().cloned().collect();
            for g in globals {
                let raw = m.sprites[&g].file.clone();
                match self.file(
                    &format!("campaign.maps[{i}].sprites.{g}"),
                    &raw,
                    vanilla::IMAGE_EXTS,
                ) {
                    Some(p) => {
                        if let Some(s) = m.sprites.get_mut(&g) {
                            s.file = p;
                        }
                    }
                    None => {
                        m.sprites.remove(&g);
                    }
                }
            }
        }
        Some(r)
    }

    /// `[abilities]`: the game's changed by name, new ones with a name; icons as files, buffs as
    /// any buff a faction names, ordnance as one of the faction's called in (or a mod's, by its
    /// full id). Abilities are the player's, the Allied side's.
    fn abilities(
        &mut self,
        f: &FactionFile,
        side: Side,
        ordnance: &[ResolvedOrdnance],
    ) -> BTreeMap<String, ResolvedAbility> {
        let mut out = BTreeMap::new();
        if !f.abilities.is_empty() && side == Side::Axis && !self.held.contains(&Side::Allied) {
            self.warn("abilities: commander abilities are the player's, on the Allied side; an Axis faction's are never used.");
        }
        for (key, def) in &f.abilities {
            let label = format!("abilities.{key}");
            let mut diags = Vec::new();
            let r = resolve_ability(&label, key, def, &mut diags);
            for d in diags {
                self.report(d);
            }
            let Some(mut r) = r else { continue };
            if let Some(icon) = &def.icon {
                r.icon = self.file(&format!("{label}.icon"), icon, vanilla::IMAGE_EXTS);
            }
            if let Some(b) = &def.buff {
                r.buff = self.buff_ref(&label, b, &format!("ability_{key}"));
            }
            self.place_files(&label, &mut r.place, &format!("ability_{key}"));
            if let Some(o) = &def.ordnance {
                let full = format!("{}:{o}", f.id);
                match ordnance.iter().find(|g| g.id == full) {
                    Some(g)
                        if ["artillery", "airstrike", "drop", "loiter", "lands"]
                            .contains(&g.kind.as_str())
                            || g.guided.is_some() =>
                    {
                        r.ordnance = Some(full);
                    }
                    Some(g) => {
                        self.error(format!(
                            "{label}.ordnance: \"{o}\" is a {} ordnance; an ability calls in artillery, an air strike, a drop, a drone or an aircraft, or fires a guided round.",
                            g.kind
                        ));
                        continue;
                    }
                    None if o.contains(':') => {
                        self.warn(format!(
                            "{label}.ordnance: \"{o}\" is not this faction's; it has to be one a mod's Lua registers (artillery, an air strike, a drop, a drone or a guided round)."
                        ));
                    }
                    None => {
                        self.error(format!(
                            "{label}.ordnance: \"{o}\" is not one of this faction's [[ordnance]] ids."
                        ));
                        continue;
                    }
                }
            }
            out.insert(key.clone(), r);
        }
        out
    }

    /// `[perks]`: the game's changed by name, new ones with a name, icons as files, buffs as
    /// any buff a faction names. Perks are the Allied soldiers'.
    fn perks(&mut self, f: &FactionFile, side: Side) -> BTreeMap<String, ResolvedPerk> {
        let mut out = BTreeMap::new();
        if !f.perks.is_empty() && side == Side::Axis && !self.held.contains(&Side::Allied) {
            self.warn(
                "perks: perks are drawn by the Allied soldiers; an Axis faction's are never used.",
            );
        }
        for (key, def) in &f.perks {
            let label = format!("perks.{key}");
            let mut diags = Vec::new();
            let r = resolve_perk(&label, key, def, &mut diags);
            for d in diags {
                self.report(d);
            }
            let Some(mut r) = r else { continue };
            if let Some(icon) = &def.icon {
                r.icon = self.file(&format!("{label}.icon"), icon, vanilla::IMAGE_EXTS);
            }
            if let Some(b) = &def.buff {
                r.buff = self.buff_ref(&label, b, &format!("perk_{key}"));
            }
            out.insert(key.clone(), r);
        }
        out
    }

    /// `[buffs]`: each checked, under `<faction id>:<name>`.
    fn buffs(&mut self, f: &FactionFile) -> BTreeMap<String, ResolvedBuff> {
        let mut out = BTreeMap::new();
        for (name, def) in &f.buffs {
            let label = format!("buffs.{name}");
            if !is_tag(name) {
                self.error(format!(
                    "{label}: a buff's name uses only letters, digits and underscores."
                ));
                continue;
            }
            let mut diags = Vec::new();
            let r = resolve_buff(&label, name, def, &mut diags);
            for d in diags {
                self.report(d);
            }
            if let Some(r) = r {
                out.insert(format!("{}:{name}", f.id), r);
            }
        }
        out
    }

    /// A buff a weapon, kind, skill or class names: one of this faction's `[buffs]` (its id
    /// gets the faction's), one of the game's, one defined in place, or (a warning) one a mod's
    /// Lua defines.
    fn buff_ref(&mut self, label: &str, r: &BuffRef, inline_name: &str) -> Option<String> {
        match r {
            BuffRef::Name(n) => {
                if self.buff_names.contains(n) {
                    Some(format!("{}:{n}", self.fid))
                } else if vanilla::GAME_BUFFS.contains(&n.as_str())
                    || self.inline_buffs.contains_key(n)
                {
                    Some(n.clone())
                } else {
                    self.warn(format!(
                        "{label}.buff: \"{n}\" is not a [buffs] entry of this faction or one of the game's buffs; it has to be one a mod's Lua defines."
                    ));
                    Some(n.clone())
                }
            }
            BuffRef::Inline(def) => {
                let id = format!("{}:{inline_name}", self.fid);
                let mut diags = Vec::new();
                let r = resolve_buff(&format!("{label}.buff"), inline_name, def, &mut diags);
                for d in diags {
                    self.report(d);
                }
                let r = r?;
                self.inline_buffs.insert(id.clone(), r);
                Some(id)
            }
        }
    }

    /// A number or `[min, max]`: min no more than max, and no less than 0 unless `negative`.
    fn dice_ok(&mut self, label: &str, d: Dice, negative: bool) -> bool {
        let (lo, hi) = d.bounds();
        if lo > hi {
            self.error(format!(
                "{label}: [{lo}, {hi}] has its smaller number second."
            ));
            return false;
        }
        if !negative && lo < 0.0 {
            self.error(format!("{label}: damage can't be less than 0."));
            return false;
        }
        true
    }

    fn check_reveal_chance(&mut self, label: &str, c: Option<f64>) {
        if c.is_some_and(|c| !(0.0..=100.0).contains(&c)) {
            self.error(format!("{label}.reveal_chance must be 0 to 100."));
        }
    }

    /// The era keys: the ones `own` sets in range; on the whole behaviour `b` (a kind's and the
    /// weapon's own), charge only for a hand-to-hand weapon. Nothing when `own` sets none.
    /// A weapon's `pose`: its name one word, its states ones the game draws a weapon in.
    fn pose_ok(&mut self, label: &str, p: &WeaponPose) -> bool {
        let mut ok = true;
        if let Some(n) = p.name.as_deref().filter(|n| !is_pose_name(n)) {
            self.error(format!(
                "{label}.pose.name: \"{n}\" is one word of letters and digits, such as \"thrust\"."
            ));
            ok = false;
        }
        for (state, h) in &p.states {
            if !vanilla::POSE_STATES.contains(&state.as_str()) {
                self.error(format!(
                    "{label}.pose.{state}: not a state the game draws a soldier's weapon in; one of {}.",
                    vanilla::POSE_STATES.join(", ")
                ));
                ok = false;
            }
            if let Some(v) = h.view.as_deref().filter(|v| !POSE_VIEWS.contains(v)) {
                self.error(format!(
                    "{label}.pose.{state}.view: \"{v}\" is not one of {}.",
                    POSE_VIEWS.join(", ")
                ));
                ok = false;
            }
            if h.scale.is_some_and(|s| !s.is_finite() || s <= 0.0) {
                self.error(format!("{label}.pose.{state}.scale: more than 0."));
                ok = false;
            }
        }
        if p.name.is_none() && p.states.is_empty() {
            self.warn(format!("{label}.pose: sets nothing."));
        }
        ok
    }

    /// `[standard_issue]`, checked: weapons and classes the game or the faction has.
    fn standard_issue(
        &mut self,
        f: &FactionFile,
        side: Side,
        known: &BTreeSet<String>,
    ) -> Option<StandardIssueDef> {
        let si = f.standard_issue.as_ref()?;
        if side != Side::Allied {
            if !self.held.contains(&Side::Allied) {
                self.warn("standard_issue: Standardization is the player's battle condition; an Axis faction's is never used.");
            }
            return None;
        }
        let classes = si
            .classes
            .iter()
            .map(|(c, t)| (format!("standard_issue.classes.{c}"), t));
        let all = si
            .keep
            .iter()
            .enumerate()
            .map(|(i, t)| (format!("standard_issue.keep[{i}]"), t))
            .chain(
                si.default
                    .iter()
                    .map(|t| ("standard_issue.default".to_string(), t)),
            )
            .chain(classes);
        let mut ok = true;
        for (at, t) in all.collect::<Vec<_>>() {
            if !known.contains(t) {
                self.error(format!("{at}: \"{t}\" is not a known weapon."));
                ok = false;
            }
        }
        for c in si.classes.keys() {
            if !vanilla::SPECS.iter().any(|(s, _)| s == c) {
                let all: Vec<&str> = vanilla::SPECS.iter().map(|(s, _)| *s).collect();
                self.error(format!(
                    "standard_issue.classes.{c}: not a class slot; use one of: {}.",
                    all.join(", ")
                ));
                ok = false;
            } else if c == "intel" {
                self.warn("standard_issue.classes.intel: the condition leaves this class its weapon, as in the game.");
            }
        }
        ok.then(|| si.clone())
    }

    fn check_era_keys(&mut self, label: &str, own: &WeaponBehaviour, b: &WeaponBehaviour) {
        if own.noise.is_some_and(|v| !(0.0..=20000.0).contains(&v)) {
            self.error(format!(
                "{label}.noise: how far its shots are heard, 0 to 20000 pixels."
            ));
        }
        if own.obstruction.is_some_and(|v| !(0.0..=5.0).contains(&v)) {
            self.error(format!(
                "{label}.obstruction: times what soldiers close by take off the aim, 0 to 5."
            ));
        }
        let mut diags = Vec::new();
        let root = self.root;
        looks::check_looks(
            label,
            own.beam.as_ref(),
            own.tracer.as_ref(),
            own.casing.as_ref(),
            &|rel| root.join(rel).is_file(),
            &mut diags,
        );
        for d in diags {
            self.report(d);
        }
        if own.ranged.is_none()
            && own.charge.is_none()
            && own.reload_time.is_none()
            && own.muzzle_smoke.is_none()
            && own.volley_stagger.is_none()
        {
            return;
        }
        let secs = |v: Option<f64>, lo: f64, hi: f64| {
            v.is_some_and(|v| !(lo..=hi).contains(&v) || !v.is_finite())
        };
        if secs(own.reload_time, 0.1, 120.0) {
            self.error(format!(
                "{label}.reload_time: seconds a reload takes, from 0.1 to 120 (the game's is 5.7)."
            ));
        }
        if secs(own.muzzle_smoke, 0.0, 30.0) {
            self.error(format!(
                "{label}.muzzle_smoke: seconds the smoke hangs, from 0 to 30."
            ));
        }
        if secs(own.volley_stagger, 0.0, 10.0) {
            self.error(format!(
                "{label}.volley_stagger: seconds a volley's shots are spread over, from 0 to 10."
            ));
        }
        if b.charge == Some(true) && b.ranged != Some(false) {
            self.warn(format!("{label}.charge: only a hand-to-hand weapon (ranged = false) charges; it does nothing here."));
        }
        if b.ranged == Some(false)
            && (b.muzzle_smoke.is_some() || b.volley_stagger.is_some() || b.fires.is_some())
        {
            self.warn(format!("{label}: a hand-to-hand weapon (ranged = false) never fires, so muzzle_smoke, volley_stagger and fires do nothing."));
        }
    }

    fn check_stats(&mut self, label: &str, s: &WeaponStats) {
        if let Some(a) = &s.action {
            if !["semi", "bolt", "auto"].contains(&a.as_str()) {
                self.error(format!(
                    "{label}.stats.action must be \"semi\", \"bolt\" or \"auto\"."
                ));
            }
        }
        if let Some(c) = &s.class {
            if !["", "smg", "lmg", "atRifle"].contains(&c.as_str()) {
                self.error(format!(
                    "{label}.stats.class must be \"\", \"smg\", \"lmg\" or \"atRifle\"."
                ));
            }
        }
        for (k, v) in [("ammo", s.ammo), ("maxAmmo", s.max_ammo)] {
            if matches!(v, Some(n) if n < 1) {
                self.error(format!("{label}.stats.{k} must be at least 1."));
            }
        }
        if let (Some(a), Some(m)) = (s.ammo, s.max_ammo) {
            if a > m {
                self.warn(format!("{label}.stats: ammo is larger than maxAmmo."));
            }
        }
        if matches!(s.rg_capable, Some(n) if n != 0 && n != 1) {
            self.error(format!("{label}.stats.rgCapable must be 0 or 1."));
        }
        for (k, v) in [
            ("range", s.range),
            ("damage", s.damage),
            ("recoil", s.recoil),
            ("bulk", s.bulk),
            ("rof", s.rof),
            ("rofTime", s.rof_time),
            ("jam", s.jam),
        ] {
            if matches!(v, Some(n) if n < 0.0 || !n.is_finite()) {
                self.error(format!("{label}.stats.{k} can't be negative."));
            }
        }
    }

    fn spawn_swap(
        &mut self,
        f: &FactionFile,
        known: &BTreeSet<String>,
    ) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (from, to) in &f.spawn_swap {
            if !vanilla::is_weapon(from) {
                self.error(format!(
                    "spawn_swap: \"{from}\" is not a vanilla weapon tag."
                ));
                continue;
            }
            if !known.contains(to) {
                self.error(format!(
                    "spawn_swap.{from}: \"{to}\" is neither a vanilla weapon nor one this faction adds."
                ));
                continue;
            }
            if from == to {
                self.warn(format!("spawn_swap.{from} swaps a weapon for itself."));
                continue;
            }
            let checks = vanilla::weapon_checks(from);
            if checks > 0 {
                self.warn(format!(
                    "spawn_swap.{from}: the game checks for \"{from}\" by name in {checks} place(s); those stop matching for swapped units. A reskin keeps them working."
                ));
            }
            out.insert(from.clone(), to.clone());
        }
        out
    }

    fn pools(
        &mut self,
        f: &FactionFile,
        known: &BTreeSet<String>,
    ) -> BTreeMap<String, ResolvedPool> {
        self.pool_table(&f.pools, known, true)
    }

    /// `[pools.<pool>]`: a weapon pool (its entries are weapon tags) or an item pool (loot item
    /// names), each with add, remove, weights and only.
    fn pool_table(
        &mut self,
        pools: &BTreeMap<String, PoolEdit>,
        known: &BTreeSet<String>,
        strict: bool,
    ) -> BTreeMap<String, ResolvedPool> {
        let mut out = BTreeMap::new();
        for (name, edit) in pools {
            let items = vanilla::is_item_pool(name);
            if !items && !vanilla::is_pool(name) {
                let all: Vec<&str> = vanilla::POOLS
                    .iter()
                    .chain(vanilla::ITEM_POOLS)
                    .map(|(p, _)| *p)
                    .collect();
                self.error(format!(
                    "pools.{name}: not a pool; use one of: {}.",
                    all.join(", ")
                ));
                continue;
            }
            let label = format!("pools.{name}");
            let mut pool = ResolvedPool::default();
            // An entry that goes in: a known weapon, or for an item pool any item name (one the
            // game doesn't have needs a mod that gives it a meaning).
            let entry_ok = |cx: &mut Self, key: &str, t: &str| -> bool {
                if items {
                    // A gun's loot name is side_<tag>; a bare tag has no image and crashes
                    // the game when the loot is drawn.
                    let gun = t.strip_prefix("side_").is_some_and(|g| known.contains(g));
                    if !gun && !vanilla::is_game_item(t) && known.contains(t) {
                        cx.warn(format!(
                            "{label}.{key}: \"{t}\" is a weapon tag; a gun in an item pool is \"side_{t}\". As written, the game crashes when it draws this loot."
                        ));
                    } else if !gun && !vanilla::is_game_item(t) {
                        cx.warn(format!(
                            "{label}.{key}: \"{t}\" is not one of the game's items (loot_medPack, side_<gun tag>, ...); it needs a mod that makes it."
                        ));
                    }
                    true
                } else if known.contains(t) {
                    true
                } else if strict {
                    cx.error(format!("{label}.{key}: \"{t}\" is not a known weapon."));
                    false
                } else {
                    cx.warn(format!(
                        "{label}.{key}: \"{t}\" is not one of the game's weapons; it needs a mod that makes it."
                    ));
                    true
                }
            };
            for t in &edit.add {
                if entry_ok(self, "add", t) && !pool.add.contains(t) {
                    pool.add.push(t.clone());
                }
            }
            for t in &edit.remove {
                let ok = if items {
                    vanilla::is_game_item(t)
                } else {
                    vanilla::is_weapon(t)
                };
                if !ok {
                    self.warn(format!(
                        "{label}.remove: \"{t}\" is not in the game's pool, so there is nothing to remove."
                    ));
                } else if !pool.remove.contains(t) {
                    pool.remove.push(t.clone());
                }
            }
            for (t, n) in &edit.weights {
                if entry_ok(self, "weights", t) {
                    pool.weights.insert(t.clone(), *n);
                }
            }
            if let Some(list) = &edit.only {
                let mut only = Vec::new();
                for t in list {
                    if entry_ok(self, "only", t) {
                        only.push(t.clone());
                    }
                }
                if only.is_empty() && pool.add.is_empty() {
                    self.error(format!(
                        "{label}.only: an empty pool; the game would have nothing to draw."
                    ));
                    continue;
                }
                if !edit.remove.is_empty() {
                    self.info(format!(
                        "{label}: with only, remove has nothing to take out; the pool is only's entries."
                    ));
                }
                pool.only = Some(only);
            }
            out.insert(name.clone(), pool);
        }
        out
    }

    fn classes(
        &mut self,
        f: &FactionFile,
        side: Side,
        known: &BTreeSet<String>,
        text: &mut BTreeMap<String, String>,
    ) -> BTreeMap<String, ResolvedClass> {
        let mut out = BTreeMap::new();
        if !f.classes.is_empty() && side == Side::Axis {
            let table = self.other_table(side, "classes");
            self.error(format!(
                "classes: only the Allied side has player classes, so they go in [{table}] instead."
            ));
            return out;
        }
        for (spec, def) in &f.classes {
            let Some((_, mouse_over)) = vanilla::SPECS.iter().find(|(s, _)| s == spec) else {
                let all: Vec<&str> = vanilla::SPECS.iter().map(|(s, _)| *s).collect();
                self.error(format!(
                    "classes.{spec}: not a class slot; use one of: {}.",
                    all.join(", ")
                ));
                continue;
            };
            let label = format!("classes.{spec}");
            let weapon_ok = |cx: &mut Self, what: &str, t: &str| -> bool {
                if known.contains(t) {
                    true
                } else {
                    cx.error(format!("{label}.{what}: \"{t}\" is not a known weapon."));
                    false
                }
            };
            let start_weapon = def
                .start_weapon
                .as_ref()
                .filter(|t| weapon_ok(self, "start_weapon", t))
                .cloned();
            let unlocks = match &def.unlocks {
                Some(u) if u.len() != 3 => {
                    self.error(format!(
                        "{label}.unlocks needs exactly 3 weapons (tiers 1 to 3)."
                    ));
                    None
                }
                Some(u) => {
                    // Check every tier so each unknown weapon is reported, not just the first.
                    let bad = u.iter().filter(|t| !weapon_ok(self, "unlocks", t)).count();
                    (bad == 0).then(|| u.clone())
                }
                None => None,
            };
            if let Some(b) = &def.bonus {
                for (k, v) in [
                    ("detect_range", b.detect_range),
                    ("mine_detect_range", b.mine_detect_range),
                ] {
                    if matches!(v, Some(n) if n <= 0.0 || !n.is_finite()) {
                        self.error(format!(
                            "{label}.bonus.{k} is a multiplier and must be above 0."
                        ));
                    }
                }
            }
            match &def.skills {
                Some(s) if s.len() != 3 => {
                    self.error(format!("{label}.skills needs exactly 3 entries."));
                }
                Some(s) => {
                    for (i, t) in s.iter().enumerate() {
                        text.insert(format!("{spec}_skillText_{}", i + 1), t.clone());
                    }
                }
                None => {}
            }
            match (&def.name, &def.description) {
                (Some(n), Some(d)) => {
                    text.insert(mouse_over.to_string(), format!("{n}, {d}"));
                }
                (Some(n), None) => {
                    // Keep vanilla's wording after the name; the runtime fills it in.
                    text.insert(format!("{mouse_over}::name"), n.clone());
                }
                (None, Some(d)) => {
                    text.insert(format!("{mouse_over}::description"), d.clone());
                }
                (None, None) => {}
            }
            if spec == "commando" {
                // Vanilla has a second, older string for the commando button.
                for (k, v) in text.clone() {
                    if let Some(rest) = k.strip_prefix("mouseOverCommandoSpec") {
                        text.insert(format!("mouseOverSOFSpec{rest}"), v);
                    }
                }
            }
            let icon = def
                .icon
                .as_ref()
                .and_then(|p| self.file(&format!("{label}.icon"), p, vanilla::IMAGE_EXTS));
            out.insert(
                spec.clone(),
                ResolvedClass {
                    start_weapon,
                    unlocks,
                    bonus: def.bonus.clone(),
                    icon,
                    buff: def
                        .buff
                        .as_ref()
                        .and_then(|r| self.buff_ref(&label, r, &format!("class_{spec}"))),
                },
            );
        }
        out
    }

    fn name_list(
        &mut self,
        label: &str,
        inline: &Option<Vec<String>>,
        file: &Option<String>,
    ) -> Vec<String> {
        match (inline, file) {
            (Some(_), Some(_)) => {
                self.error(format!("{label}: give the list or the file, not both."));
                Vec::new()
            }
            (Some(v), None) => v
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            (None, Some(p)) => self.lines_file(&format!("{label}_file"), p),
            (None, None) => Vec::new(),
        }
    }

    fn name_pool(&mut self, label: &str, p: &NamePool) -> Option<ResolvedNamePool> {
        let first = self.name_list(&format!("{label}.first"), &p.first, &p.first_file);
        let last = self.name_list(&format!("{label}.last"), &p.last, &p.last_file);
        let format = p.format.unwrap_or_default();
        // A missing or unreadable file is already reported; don't pile on.
        let last_given = p.last.is_some() || p.last_file.is_some();
        let first_given = p.first.is_some() || p.first_file.is_some();
        if last.is_empty() {
            if !last_given && (!first.is_empty() || p.format.is_some()) {
                self.error(format!("{label}: needs last names (last or last_file)."));
            }
            return None;
        }
        if format == NameFormat::Full && first.is_empty() {
            if !first_given {
                self.error(format!(
                    "{label}: format = \"full\" needs first names (first or first_file)."
                ));
            }
            return None;
        }
        if format == NameFormat::Initial && !first.is_empty() {
            self.info(format!(
                "{label}: first names are only used with format = \"full\"; vanilla style is an initial."
            ));
        }
        Some(ResolvedNamePool {
            first,
            last,
            format,
        })
    }

    fn names(&mut self, f: &FactionFile, side: Side) -> Option<ResolvedNames> {
        let n = f.names.as_ref()?;
        if side == Side::Axis {
            self.warn("names: on the Axis side the game shows none of them. German soldiers have no names, and the enemy commander in Trench mode has the game's own. Leave it out.");
        }
        let soldiers = self.name_pool(
            "names",
            &NamePool {
                first: n.first.clone(),
                last: n.last.clone(),
                first_file: n.first_file.clone(),
                last_file: n.last_file.clone(),
                format: n.format,
            },
        );
        let mut french = n
            .french
            .as_ref()
            .and_then(|p| self.name_pool("names.french", p));
        let mut units = BTreeMap::new();
        for (unit, pool) in n.units.iter().flatten() {
            if !NAMED_UNITS.contains(&unit.as_str()) {
                self.warn(format!(
                    "names.units.{unit}: the game names only these units apart: {}. The base soldiers take [names] itself; this one is ignored.",
                    NAMED_UNITS.join(", ")
                ));
                continue;
            }
            let Some(p) = self.name_pool(&format!("names.units.{unit}"), pool) else {
                continue;
            };
            if unit == "french" {
                if french.is_some() {
                    self.warn("names: french and units.french both set; units.french is used.");
                }
                french = Some(p);
            } else {
                units.insert(unit.clone(), p);
            }
        }
        let vehicles = self.name_list("names.vehicles", &n.vehicles, &n.vehicles_file);
        Some(ResolvedNames {
            soldiers,
            french,
            vehicles,
            units,
        })
    }

    fn voices(&mut self, f: &FactionFile, side: Side) -> Vec<ResolvedVoiceDir> {
        let Some(v) = &f.voices else {
            return Vec::new();
        };
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        for (from, to) in &v.map {
            if is_identifier(from) && is_identifier(to) {
                map.insert(from.to_ascii_lowercase(), to.clone());
            } else {
                self.error(format!("voices.map: \"{from}\" = \"{to}\" must both be plain file names without extensions."));
            }
        }
        let mut dirs: Vec<(String, String)> = Vec::new();
        if let Some(folder) = &v.folder {
            dirs.push((side.as_str().to_string(), folder.clone()));
        }
        for (vanilla_dir, folder) in &v.dirs {
            if !vanilla::voice_dirs(side).contains(&vanilla_dir.as_str()) {
                self.error(format!(
                    "voices.dirs: the {} have no \"{vanilla_dir}\" voice folder; use one of: {}.",
                    side.label(),
                    vanilla::voice_dirs(side).join(", ")
                ));
                continue;
            }
            if dirs.iter().any(|(d, _)| d == vanilla_dir) {
                self.error(format!("voices: \"{vanilla_dir}\" is given twice."));
                continue;
            }
            dirs.push((vanilla_dir.clone(), folder.clone()));
        }
        if dirs.is_empty() {
            self.error("voices: needs folder (and optionally dirs).");
        }
        let fill = v.fill_missing.unwrap_or(true);
        let mut out = Vec::new();
        for (vanilla_dir, folder) in dirs {
            let label = if vanilla_dir == side.as_str() {
                "voices.folder".to_string()
            } else {
                format!("voices.dirs.{vanilla_dir}")
            };
            let Some(dir) = self.folder(&label, &folder) else {
                continue;
            };
            let mut exact = BTreeMap::new();
            let mut numbered: BTreeMap<String, Vec<(u32, String)>> = BTreeMap::new();
            for (name, path) in self.list_dir(&dir) {
                if !vanilla::AUDIO_EXTS.contains(&ext_of(&name).as_str()) {
                    continue;
                }
                let stem = stem_of(&name);
                let renamed = match map.get(&stem.to_ascii_lowercase()) {
                    Some(to) => to.clone(),
                    None => match split_number(stem) {
                        Some((pfx, n)) => match map.get(&pfx.to_ascii_lowercase()) {
                            Some(to) => format!("{to}{n}"),
                            None => stem.to_string(),
                        },
                        None => stem.to_string(),
                    },
                };
                if let Some((pfx, n)) = split_number(&renamed) {
                    numbered
                        .entry(pfx.to_string())
                        .or_default()
                        .push((n, path.clone()));
                }
                exact.insert(renamed, path);
            }
            if exact.is_empty() {
                self.warn(format!("{label}: no sound files in \"{dir}\"."));
            }
            let pools: BTreeMap<String, Vec<String>> = numbered
                .into_iter()
                .map(|(k, mut v)| {
                    v.sort();
                    (k, v.into_iter().map(|(_, p)| p).collect())
                })
                .collect();
            let game_dir = format!("sounds/vo/{vanilla_dir}");
            let lines = voice_lines(&game_dir, fill, &exact, &pools);
            // A recording no game line takes: said, with the names the folder's lines have.
            let used: BTreeSet<&String> = lines.iter().flat_map(|l| &l.files).collect();
            for (stem, path) in &exact {
                if used.contains(path) {
                    continue;
                }
                let near: Vec<&str> = vanilla::game_sounds()
                    .iter()
                    .filter(|s| s.folder == game_dir)
                    .map(|s| s.file)
                    .filter(|f| {
                        let (f, s) = (f.to_ascii_lowercase(), stem.to_ascii_lowercase());
                        let base = s.trim_end_matches(|c: char| c.is_ascii_digit());
                        f.starts_with(base) || base.starts_with(&f)
                    })
                    .take(5)
                    .collect();
                self.warn(format!(
                    "{label}: {path} is not one of the game's voice lines in {game_dir} (named {stem}), so it is left out.{}",
                    if near.is_empty() {
                        String::new()
                    } else {
                        format!(" The game's files there start: {}.", near.join(", "))
                    }
                ));
            }
            out.push(ResolvedVoiceDir {
                vanilla_dir: game_dir,
                fill_missing: fill,
                exact,
                pools,
                lines,
            });
        }
        out
    }

    fn globals_map(
        &mut self,
        section: &str,
        map: &BTreeMap<String, String>,
        exts: &[&str],
    ) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (global, raw) in map {
            if !is_identifier(global) {
                self.error(format!(
                    "{section}: \"{global}\" is not a valid game global name."
                ));
                continue;
            }
            if let Some(p) = self.file(&format!("{section}.{global}"), raw, exts) {
                out.insert(global.clone(), p);
            }
        }
        out
    }

    /// A weapon's `sound` given by name: one the game loads, one of the file's `[sounds]`, or a
    /// new one in the mod's `assets/`.
    fn weapon_sound_name(&mut self, label: &str, f: &FactionFile, name: &str) {
        if vanilla::is_single_sound(name)
            || f.sounds.contains_key(name)
            || has_sound_asset(&self.root.join("assets"), name)
        {
            return;
        }
        let hint = match vanilla::game_sound(name) {
            Some(set) => format!(
                "the game has {} sounds of this name, each by its number: write {name}1 to {name}{}",
                set.files, set.files
            ),
            None => {
                let near = vanilla::near_sounds(name);
                let near = if near.is_empty() {
                    String::new()
                } else {
                    format!(" (nearest: {})", near.join(", "))
                };
                format!("the game has no sound {name}{near}, and the mod has none of that name in assets/")
            }
        };
        self.warn(format!(
            "{label}.sound: {hint}. Unless code of yours loads it, the weapon keeps its base weapon's sound. A file is written with its folder or ending, such as \"weapons/{name}.wav\"."
        ));
    }

    /// `[sounds]` names: the game's, a set's by its number. A new one is only heard when
    /// something plays it: a weapon or a turret of the faction's by its `sound`.
    fn sound_names(&mut self, f: &FactionFile, sounds: &BTreeMap<String, String>) {
        let turrets = f
            .vehicles
            .iter()
            .filter_map(|v| v.turrets.as_ref())
            .chain(f.vehicle_variants.iter().filter_map(|v| v.turrets.as_ref()))
            .flatten()
            .filter_map(|t| t.gun.as_ref()?.sound.as_deref());
        let played: BTreeSet<&str> = f
            .weapons
            .iter()
            .filter_map(|w| w.sound.as_deref())
            .chain(turrets)
            .collect();
        for name in sounds.keys() {
            if let Some(set) = vanilla::game_sound(name).filter(|s| s.pool) {
                self.warn(format!(
                    "sounds.{name}: the game has {} sounds of this name and plays them by number, so this changes none. Write {name}1 to {name}{}, or use [sound_lines] for all of them.",
                    set.files, set.files
                ));
            } else if !vanilla::is_game_sound(name) && !played.contains(name.as_str()) {
                let near = vanilla::near_sounds(name);
                let hint = if near.is_empty() {
                    String::new()
                } else {
                    format!(" (nearest: {})", near.join(", "))
                };
                self.warn(format!(
                    "sounds.{name}: the game has no sound {name}{hint}, so this changes nothing in the game; only code of yours can play it."
                ));
            }
        }
    }

    /// `[sprites]`: the image files, and the sizes and places of the entries that give one.
    fn sprites(
        &mut self,
        map: &BTreeMap<String, SpriteEntry>,
    ) -> (
        BTreeMap<String, String>,
        BTreeMap<String, ResolvedSpriteSize>,
        BTreeMap<String, ResolvedSpriteVariants>,
    ) {
        let mut files = BTreeMap::new();
        let mut sizes = BTreeMap::new();
        let mut variants = BTreeMap::new();
        for (global, entry) in map {
            if !is_identifier(global) {
                self.error(format!(
                    "sprites: \"{global}\" is not a valid game global name."
                ));
                continue;
            }
            let label = format!("sprites.{global}");
            let new = matches!(entry, SpriteEntry::Table(t) if t.new);
            if !new && !vanilla::is_image(global) && !is_building_image(global) {
                self.warn(format!(
                    "{label}: {}. A new image of the mod's takes new = true: {global} = {{ file = \"...\", new = true }}.",
                    vanilla::no_such_image(global)
                ));
            }
            if let Some(note) = vanilla::undrawn_turret_note(global) {
                self.warn(format!("{label}: {note}"));
            }
            let file = match entry.file() {
                Some(raw) => match self.file(&label, raw, vanilla::IMAGE_EXTS) {
                    Some(p) => Some(p),
                    None => continue,
                },
                None => None,
            };
            if let SpriteEntry::Table(t) = entry {
                let mut d = Vec::new();
                let rule = check_sprite_table(&label, global, t, file.is_some(), &mut d);
                for x in d {
                    self.report(x);
                }
                match rule {
                    None => continue,
                    Some(Some(r)) => {
                        sizes.insert(global.clone(), r);
                    }
                    Some(None) => {}
                }
                if let Some(v) = self.sprite_variants(&label, global, t) {
                    variants.insert(global.clone(), v);
                }
            }
            if let Some(p) = file {
                files.insert(global.clone(), p);
            }
        }
        (files, sizes, variants)
    }

    /// A `[sprites]` entry's variants, checked, with their files: None when it has none or one
    /// is wrong. A variant whose file is missing is left out.
    fn sprite_variants(
        &mut self,
        label: &str,
        global: &str,
        t: &SpriteTable,
    ) -> Option<ResolvedSpriteVariants> {
        if t.variants.is_empty() && t.weight.is_none() {
            return None;
        }
        let mut d = Vec::new();
        let ok = check_sprite_variants(label, global, &t.variants, t.weight, &mut d);
        for x in d {
            self.report(x);
        }
        if !ok {
            return None;
        }
        let mut list = Vec::new();
        for (i, v) in t.variants.iter().enumerate() {
            let at = format!("{label}.variants[{i}]");
            let mut file = |k: &str, raw: &Option<String>| -> Result<Option<String>, ()> {
                match raw {
                    Some(raw) => self
                        .file(&format!("{at}.{k}"), raw, vanilla::IMAGE_EXTS)
                        .map(Some)
                        .ok_or(()),
                    None => Ok(None),
                }
            };
            let (Ok(f), Ok(floor), Ok(roof), Ok(destroyed)) = (
                file("file", &v.file),
                file("floor", &v.floor),
                file("roof", &v.roof),
                file("destroyed", &v.destroyed),
            ) else {
                continue;
            };
            let mut quiet = Vec::new();
            let r#where = v
                .r#where
                .as_ref()
                .and_then(|w| campaign::resolve_where(&at, w, &mut quiet));
            list.push(ResolvedSpriteVariant {
                file: f,
                floor,
                roof,
                destroyed,
                weight: v.weight.unwrap_or(1.0),
                r#where,
            });
        }
        Some(ResolvedSpriteVariants {
            weight: t.weight,
            list,
        })
    }

    /// `[ranks]`: up to four names per list, none empty.
    fn ranks(&mut self, r: Option<&RanksDef>, side: Side) -> Option<ResolvedRanks> {
        let r = r?;
        if r.sarge.is_some() && side == Side::Axis {
            self.warn(
                "ranks.sarge: the Sarge is the Allies'; on the Axis side it is never used."
                    .to_string(),
            );
        }
        if side == Side::Axis {
            for (key, set) in [
                ("soldier", r.soldier.is_some()),
                ("officer", r.officer.is_some()),
                ("recruit", r.recruit.is_some()),
                ("cadet", r.cadet.is_some()),
            ] {
                if set {
                    self.warn(format!(
                        "ranks.{key}: the game shows the ranks of the player's soldiers only; on the Axis side it is never used."
                    ));
                }
            }
        }
        let mut bad = false;
        for (key, list) in [("soldier", &r.soldier), ("officer", &r.officer)] {
            if let Some(list) = list {
                if list.len() > 4 {
                    self.error(format!(
                        "ranks.{key}: the game has four ranks (0 to 3); this list has {}.",
                        list.len()
                    ));
                    bad = true;
                }
                if list.iter().any(|n| n.trim().is_empty()) {
                    self.error(format!("ranks.{key}: a rank name can't be empty."));
                    bad = true;
                }
            }
        }
        for (key, name) in [
            ("recruit", &r.recruit),
            ("cadet", &r.cadet),
            ("sarge", &r.sarge),
        ] {
            if name.as_deref().is_some_and(|n| n.trim().is_empty()) {
                self.error(format!("ranks.{key}: a rank name can't be empty."));
                bad = true;
            }
        }
        let mut promotion_skill = r.promotion_skill.clone().unwrap_or_default();
        if !promotion_skill.is_empty() && side == Side::Axis {
            self.warn(
                "ranks.promotion_skill: promotions are the Allies'; on the Axis side it is never used."
                    .to_string(),
            );
            promotion_skill.clear();
        }
        if promotion_skill.len() > 3 {
            self.error(format!(
                "ranks.promotion_skill: a soldier is promoted three times (to ranks 1, 2 and 3); this list has {}.",
                promotion_skill.len()
            ));
            bad = true;
        }
        if promotion_skill.iter().any(|n| !(0..=100).contains(n)) {
            self.error("ranks.promotion_skill: each gain must be 0 to 100.".to_string());
            bad = true;
        }
        if bad {
            return None;
        }
        Some(ResolvedRanks {
            promotion_skill,
            soldier: r.soldier.clone().unwrap_or_default(),
            officer: r.officer.clone().unwrap_or_default(),
            recruit: r.recruit.clone(),
            cadet: r.cadet.clone(),
            sarge: if side == Side::Allied {
                r.sarge.clone()
            } else {
                None
            },
        })
    }

    fn intro(&mut self, i: Option<&IntroDef>, side: Side) -> Option<ResolvedIntro> {
        let i = i?;
        let mut out = ResolvedIntro {
            lines: i.lines.clone(),
            ..Default::default()
        };
        for (key, v) in [("date", &i.date), ("unit", &i.unit)] {
            let Some(v) = v else { continue };
            if v.trim().is_empty() {
                self.error(format!("intro.{key} can't be empty."));
            } else if side == Side::Axis {
                self.warn(format!(
                    "intro.{key}: the landing is the Allies'; on the Axis side it is never shown."
                ));
            } else if key == "date" {
                out.date = Some(v.clone());
            } else {
                out.unit = Some(v.clone());
            }
        }
        if let Some(y) = &i.years {
            if side == Side::Axis {
                self.warn("intro.years: the memorial and the fallen are the Allies'; on the Axis side they are never shown.".to_string());
            } else if y.is_empty() || y.len() > 2 || y.iter().any(|v| !(1..=9999).contains(v)) {
                self.error(
                    "intro.years: one or two years, such as [2016] or [2016, 2017].".to_string(),
                );
            } else {
                let late = y.get(1).copied().unwrap_or(y[0]);
                if late < y[0] {
                    self.warn("intro.years: the second year comes before the first.".to_string());
                }
                out.years = Some([y[0], late]);
            }
        }
        if out.lines.len() > 4 {
            self.warn(format!(
                "intro.lines: {} lines; the first screen has room for about 4 under the logo.",
                out.lines.len()
            ));
        }
        if out == ResolvedIntro::default() {
            self.warn("intro: sets nothing.".to_string());
            return None;
        }
        Some(out)
    }

    /// `[[vehicle_variants]]`: of a vehicle of the side, a unique id, images as files, numbers
    /// as a vehicle's.
    fn vehicle_variants(&mut self, f: &FactionFile, side: Side) -> Vec<ResolvedVehicleVariant> {
        self.variants_of(f, Some(side))
    }

    /// `side` is none for an ordinary mod, whose variants are of either side's vehicles.
    fn variants_of(&mut self, f: &FactionFile, side: Option<Side>) -> Vec<ResolvedVehicleVariant> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, v) in f.vehicle_variants.iter().enumerate() {
            let label = format!("vehicle_variants[{i}] ({})", v.id);
            let whose = vanilla::vehicle_side(&v.of);
            if whose.is_none() || side.is_some_and(|s| whose != Some(s)) {
                if let (Some(side), Some(_)) = (side, whose) {
                    self.error(format!(
                        "{label}.of: \"{}\" belongs to the {}, so this variant goes in [[{}]] instead.",
                        v.of,
                        side.other().label(),
                        self.other_table(side, "vehicle_variants")
                    ));
                } else {
                    self.error(format!(
                        "{label}.of: \"{}\" is not a vanilla vehicle.",
                        v.of
                    ));
                }
                continue;
            }
            if !is_tag(&v.id) {
                self.error(format!("{label}.id: letters, digits and underscores."));
                continue;
            }
            if !seen.insert(v.id.clone()) {
                self.error(format!("{label}: the id \"{}\" is used twice.", v.id));
                continue;
            }
            if vanilla::vehicle_side(&v.id).is_some() {
                self.error(format!(
                    "{label}.id: \"{}\" is a game vehicle's tag; give the variant its own id.",
                    v.id
                ));
                continue;
            }
            let weight = v.weight.unwrap_or(1.0);
            if weight < 0.0 {
                self.error(format!("{label}.weight: no less than 0."));
                continue;
            }
            let mut parts = BTreeMap::new();
            let named = [
                ("body", &v.body),
                ("turret", &v.turret),
                ("driver", &v.driver),
                ("gunner", &v.gunner),
                ("icon", &v.icon),
                ("husk", &v.husk),
            ];
            for (key, val) in named {
                let Some(raw) = val else { continue };
                let suffix = vanilla::VEHICLE_PARTS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, s)| *s)
                    .unwrap_or("");
                if let Some(p) = self.file(&format!("{label}.{key}"), raw, vanilla::IMAGE_EXTS) {
                    parts.insert(suffix.to_string(), p);
                }
            }
            for (suffix, raw) in &v.parts {
                if suffix.is_empty()
                    || !suffix
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.error(format!(
                        "{label}.parts: \"{suffix}\" is not a valid part name."
                    ));
                    continue;
                }
                let global = format!("{}{suffix}", v.of);
                if !vanilla::is_image(&global) {
                    self.warn(format!(
                        "{label}.parts.{suffix}: {}, so this part is never drawn.",
                        vanilla::no_such_image(&global)
                    ));
                }
                if let Some(p) =
                    self.file(&format!("{label}.parts.{suffix}"), raw, vanilla::IMAGE_EXTS)
                {
                    parts.insert(suffix.clone(), p);
                }
            }
            for suffix in parts.keys() {
                if let Some(note) = vanilla::undrawn_turret_note(&format!("{}{suffix}", v.of)) {
                    self.warn(format!("{label}: {note}"));
                }
            }
            let debris = match &v.debris {
                Some(d) => self.numbered(&format!("{label}.debris"), d, vanilla::IMAGE_EXTS),
                None => Vec::new(),
            };
            let call_signs = self.name_list(
                &format!("{label}.call_signs"),
                &v.call_signs,
                &v.call_signs_file,
            );
            let mut diags = Vec::new();
            let mut tweak = resolve_vehicle_tweak(
                &label,
                &v.of,
                &v.stats,
                &v.scale,
                v.deflect,
                v.deflect_behind,
                v.damage_from.as_ref(),
                None,
                v.fixed_gun,
                &mut diags,
            );
            let root = self.root;
            tweak.guns(
                &label,
                v.machine_gun.as_ref(),
                v.main_gun.as_ref(),
                &|rel| root.join(rel).is_file(),
                &mut diags,
            );
            for d in diags {
                self.report(d);
            }
            let overlays = v.overlays.as_ref().map(|list| self.overlays(&label, list));
            let (fires, muzzle) = self.vehicle_fires(f, &label, v.fires.as_deref(), v.muzzle);
            let turrets = v.turrets.as_ref().map(|list| self.turrets(f, &label, list));
            let dismounts = v.dismounts.as_ref().and_then(|d| {
                let mut diags = Vec::new();
                let r = check_dismounts(&label, &v.of, d, &mut diags);
                for d in diags {
                    self.report(d);
                }
                r
            });
            out.push(ResolvedVehicleVariant {
                of: v.of.clone(),
                id: v.id.clone(),
                weight,
                name: v.name.clone(),
                parts,
                debris,
                call_signs,
                tweak,
                overlays,
                fires,
                muzzle,
                turrets,
                dismounts,
            });
        }
        out
    }

    /// A vehicle's or variant's fires and muzzle, checked: the faction's own ordnance (a thrown
    /// or rifle one) under the faction's id; an id with a colon (a mod's) or "" as written.
    fn vehicle_fires(
        &mut self,
        f: &FactionFile,
        label: &str,
        fires: Option<&str>,
        muzzle: Option<[f64; 2]>,
    ) -> (Option<String>, Option<[f64; 2]>) {
        let mut diags = Vec::new();
        let (fires, muzzle) = check_fires(label, fires, muzzle, &mut diags);
        for d in diags {
            self.report(d);
        }
        let Some(id) = fires else {
            return (None, muzzle);
        };
        match self.gun_ordnance(f, label, id) {
            Some(id) => (Some(id), muzzle),
            None => (None, None),
        }
    }

    /// A gun's `fires` id: the faction's own ordnance (a thrown, rifle or launcher one) under the
    /// faction's id; an id with a colon (a mod's) or "" as written. None: left out.
    fn gun_ordnance(&mut self, f: &FactionFile, label: &str, id: String) -> Option<String> {
        if id.is_empty() || id.contains(':') {
            return Some(id);
        }
        match f.ordnance.iter().find(|o| o.id == id) {
            Some(o)
                if o.kind
                    .as_deref()
                    .is_some_and(|k| !matches!(k, "thrown" | "rifle" | "launcher")) =>
            {
                self.error(format!(
                    "{label}.fires: [[ordnance]] {id} is kind = \"{}\"; a gun fires a thrown one (lobbed; impact = true makes it go off where it lands), a rifle one or a launcher one (both fly flat).",
                    o.kind.as_deref().unwrap_or_default()
                ));
                None
            }
            Some(_) => Some(format!("{}:{id}", f.id)),
            None => {
                self.warn(format!(
                    "{label}.fires: \"{id}\" is not an [[ordnance]] id of this faction; give a mod's as \"<mod id>:<id>\", or the gun fires the game's shot."
                ));
                Some(id)
            }
        }
    }

    /// A vehicle's or variant's turrets: checked, parents first, each file in the faction's
    /// folder (one that is not there leaves a bare mount) and each gun's fires resolved.
    fn turrets(&mut self, f: &FactionFile, label: &str, list: &[TurretDef]) -> Vec<TurretDef> {
        let mut diags = Vec::new();
        let checked = resolve_turrets(label, list, &mut diags);
        for d in diags {
            self.report(d);
        }
        let mut out = Vec::new();
        for (i, mut t) in checked {
            if let Some(file) = t.file.take() {
                let at = format!("{label}.turrets[{i}].file");
                t.file = self.file(&at, &file, vanilla::IMAGE_EXTS);
            }
            if let Some(g) = t.gun.as_mut() {
                let mut diags = Vec::new();
                let root = self.root;
                looks::check_looks(
                    &format!("{label}.turrets[{i}].gun"),
                    None,
                    g.tracer.as_ref(),
                    g.casing.as_ref(),
                    &|rel| root.join(rel).is_file(),
                    &mut diags,
                );
                for d in diags {
                    self.report(d);
                }
                if let Some(id) = g.fires.take() {
                    let at = format!("{label}.turrets[{i}].gun");
                    g.fires = self.gun_ordnance(f, &at, id.trim().to_string());
                    if g.fires.as_deref() == Some("") {
                        g.fires = None;
                    }
                }
            }
            out.push(t);
        }
        out
    }

    /// A vehicle's or variant's overlays: checked, each file in the faction's folder.
    fn overlays(&mut self, label: &str, list: &[OverlayDef]) -> Vec<ResolvedOverlay> {
        let mut diags = Vec::new();
        let checked = resolve_overlays(label, list, &mut diags);
        for d in diags {
            self.report(d);
        }
        let mut out = Vec::new();
        for (i, mut o) in checked {
            let at = format!("{label}.overlays[{i}].file");
            if let Some(p) = self.file(&at, &o.file, vanilla::IMAGE_EXTS) {
                o.file = p;
                out.push(o);
            }
        }
        out
    }

    fn vehicles(&mut self, f: &FactionFile, side: Side) -> Vec<ResolvedVehicle> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, v) in f.vehicles.iter().enumerate() {
            let tag = &v.reskin;
            let label = format!("vehicles[{i}] ({tag})");
            if !vanilla::vehicles(side).contains(&tag.as_str()) {
                if vanilla::vehicles(side.other()).contains(&tag.as_str()) {
                    self.error(format!(
                        "{label}: \"{tag}\" belongs to the {}, so its entry goes in [[{}]] instead.",
                        side.other().label(),
                        self.other_table(side, "vehicles")
                    ));
                } else {
                    self.error(format!("{label}: \"{tag}\" is not a vanilla vehicle."));
                }
                continue;
            }
            if !seen.insert(tag.clone()) {
                self.error(format!("{label}: \"{tag}\" is reskinned more than once."));
                continue;
            }
            let mut parts = BTreeMap::new();
            let named = [
                ("body", &v.body),
                ("turret", &v.turret),
                ("driver", &v.driver),
                ("gunner", &v.gunner),
                ("icon", &v.icon),
                ("husk", &v.husk),
            ];
            for (key, val) in named {
                let Some(raw) = val else { continue };
                let suffix = vanilla::VEHICLE_PARTS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, s)| *s)
                    .unwrap_or("");
                if let Some(p) = self.file(&format!("{label}.{key}"), raw, vanilla::IMAGE_EXTS) {
                    parts.insert(format!("{tag}{suffix}"), p);
                }
            }
            for (suffix, raw) in &v.parts {
                if !suffix
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                    || suffix.is_empty()
                {
                    self.error(format!(
                        "{label}.parts: \"{suffix}\" is not a valid part name."
                    ));
                    continue;
                }
                let global = format!("{tag}{suffix}");
                if !vanilla::is_image(&global) {
                    self.warn(format!(
                        "{label}.parts.{suffix}: {}, so this part is never drawn.",
                        vanilla::no_such_image(&global)
                    ));
                }
                if let Some(p) =
                    self.file(&format!("{label}.parts.{suffix}"), raw, vanilla::IMAGE_EXTS)
                {
                    parts.insert(global, p);
                }
            }
            for global in parts.keys() {
                if let Some(note) = vanilla::undrawn_turret_note(global) {
                    self.warn(format!("{label}: {note}"));
                }
            }
            let debris = match &v.debris {
                Some(d) => self.numbered(&format!("{label}.debris"), d, vanilla::IMAGE_EXTS),
                None => Vec::new(),
            };
            let call_signs = self.name_list(
                &format!("{label}.call_signs"),
                &v.call_signs,
                &v.call_signs_file,
            );
            let spawner = if call_signs.is_empty() {
                None
            } else {
                // Without one of these, QM.Vehicles names it as it spawns.
                vanilla::vehicle_spawner(tag).map(str::to_string)
            };
            let mut diags = Vec::new();
            let mut tweak = resolve_vehicle_tweak(
                &label,
                tag,
                &v.stats,
                &v.scale,
                v.deflect,
                v.deflect_behind,
                v.damage_from.as_ref(),
                v.swap.as_ref(),
                v.fixed_gun,
                &mut diags,
            );
            let root = self.root;
            tweak.guns(
                &label,
                v.machine_gun.as_ref(),
                v.main_gun.as_ref(),
                &|rel| root.join(rel).is_file(),
                &mut diags,
            );
            for d in diags {
                self.report(d);
            }
            if v.weight.is_some_and(|w| w < 0.0) {
                self.error(format!("{label}.weight: no less than 0."));
            }
            let overlays = v.overlays.as_ref().map(|list| self.overlays(&label, list));
            let (fires, muzzle) = self.vehicle_fires(f, &label, v.fires.as_deref(), v.muzzle);
            let turrets = v.turrets.as_ref().map(|list| self.turrets(f, &label, list));
            let dismounts = v.dismounts.as_ref().and_then(|d| {
                let mut diags = Vec::new();
                let r = check_dismounts(&label, tag, d, &mut diags);
                for d in diags {
                    self.report(d);
                }
                r
            });
            if parts.is_empty()
                && debris.is_empty()
                && v.name.is_none()
                && call_signs.is_empty()
                && tweak.is_empty()
                && v.weight.is_none()
                && overlays.is_none()
                && fires.is_none()
                && turrets.is_none()
                && dismounts.is_none()
            {
                self.warn(format!(
                    "{label}: sets nothing, so this vehicle stays vanilla."
                ));
            }
            out.push(ResolvedVehicle {
                tag: tag.clone(),
                name: v.name.clone(),
                parts,
                debris,
                call_signs,
                spawner,
                tweak,
                weight: v.weight,
                overlays,
                fires,
                muzzle,
                turrets,
                dismounts,
            });
        }
        out
    }
}

/// Picks one faction per side from `(priority, mod id, faction)` candidates: the highest
/// priority wins, ties go to the mod id that sorts last (it would also load last).
/// Returns the winners and a message for every faction left out.
pub fn pick_active<T: Clone>(
    candidates: &[(i32, String, Side, T)],
) -> (Vec<(String, T)>, Vec<String>) {
    let mut winners: BTreeMap<Side, (i32, String, T)> = BTreeMap::new();
    for (prio, mod_id, side, item) in candidates {
        let better = match winners.get(side) {
            Some((p, m, _)) => (*prio, mod_id) >= (*p, m),
            None => true,
        };
        if better {
            winners.insert(*side, (*prio, mod_id.clone(), item.clone()));
        }
    }
    let mut skipped = Vec::new();
    for (_, mod_id, side, _) in candidates {
        if let Some((_, w, _)) = winners.get(side) {
            if w != mod_id {
                skipped.push(format!(
                    "Faction mod '{mod_id}' also replaces the {}; only '{w}' is used. Enable one faction per side.",
                    side.label()
                ));
            }
        }
    }
    (
        winners.into_values().map(|(_, m, t)| (m, t)).collect(),
        skipped,
    )
}

/// `<frame>_over` of a frame `known` has that a soldier holds a launcher in.
fn over_of(frame: &str, known: &[&str]) -> bool {
    frame
        .strip_suffix("_over")
        .is_some_and(|b| vanilla::HOLD_FRAMES.contains(&b) && known.contains(&b))
}

/// Whether any unit, variant or class look of the file (either half) has a hold point.
fn has_hold(f: &FactionFile) -> bool {
    let units = |u: &BTreeMap<String, UnitDef>| {
        u.values()
            .any(|d| !d.hold.is_empty() || d.variants.iter().any(|v| !v.hold.is_empty()))
    };
    let classes = |c: &BTreeMap<String, ClassDef>| c.values().any(|d| !d.hold.is_empty());
    units(&f.units)
        || classes(&f.classes)
        || [&f.allied, &f.axis]
            .into_iter()
            .flatten()
            .any(|h| units(&h.units) || classes(&h.classes))
}

/// A unit's tag and, for `base`, the tags of the units left out that wear its art.
fn wearer_tags(f: &FactionFile, side: Side, unit: &str, tag: &str) -> Vec<String> {
    let mut tags = vec![tag.to_string()];
    if unit == "base" {
        for (other, other_tag) in vanilla::variants(side) {
            // A unit with a fallback (tank_crew) wears its fallback's, not base's.
            if *other != "base"
                && !f.units.contains_key(*other)
                && vanilla::fallback_unit(side, other).is_none()
            {
                tags.push(other_tag.to_string());
            }
        }
    }
    tags
}

#[cfg(test)]
mod tests;
