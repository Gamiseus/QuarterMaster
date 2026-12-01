//! Faction mods: a `faction.toml` that lets an army take over the Allied or German side.
//!
//! [`load_faction`] reads and checks the file against the mod folder, and returns a
//! [`ResolvedFaction`]: everything the game-side runtime needs, with every file found and every
//! text string worked out. QuarterMaster's loader turns that into Lua (see `qm-core`).
//!
//! Design: `docs/specs/2026-11-07-faction-framework-design.md`.

pub mod vanilla;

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
    #[serde(default)]
    pub vehicles: Vec<VehicleDef>,
    #[serde(default)]
    pub vehicle_variants: Vec<VehicleVariantDef>,
    #[serde(default)]
    pub explosions: Vec<ExplosionDef>,
    #[serde(default)]
    pub ordnance: Vec<OrdnanceDef>,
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
    "buffs",
    "perks",
    "abilities",
    "conditions",
    "pools",
    "text",
    "strings",
    "sprites",
    "sounds",
    "explosions",
    "ordnance",
    "hooks",
    "allied",
    "axis",
];

/// `[intro]`: the words of the game's opening.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntroDef {
    /// The date over the landing (the game's "June 6, 1944"). The Allies' only.
    pub date: Option<String>,
    /// The unit line under it (the game's "Company C, 116th Regiment, 29th div"). The Allies' only.
    pub unit: Option<String>,
    /// Lines shown on the first screen, under "URB and the MNB community presents".
    #[serde(default)]
    pub lines: Vec<String>,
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
    /// With `buff_radius`: "allies" (the default), "enemies" or "all".
    pub buff_targets: Option<String>,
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
    pub id: String,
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
    /// `"thrown"` (a hand grenade, the default), `"rifle"` (a rifle grenade), `"mortar"` (a
    /// soldier's mortar rounds), `"artillery"` (a barrage), `"airstrike"` (a plane's run) or
    /// `"drop"` (a supply crate by parachute).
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
    /// A mortar's rounds per use, or an artillery barrage's shells.
    pub shots: Option<u32>,
    /// How far each round or shell lands from the last spot.
    pub spread: Option<f64>,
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
    #[serde(default)]
    pub replaces_bombing: bool,
    #[serde(default)]
    pub replaces_strafing: bool,
    #[serde(default)]
    pub replaces_drop: bool,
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
    pub casing: Option<Casing>,
    pub pellets: Option<bool>,
    pub tracer: Option<Tracer>,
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
}

impl WeaponDef {
    /// The behaviour keys set on the weapon itself.
    pub fn own_behaviour(&self) -> WeaponBehaviour {
        WeaponBehaviour {
            ammo: self.ammo,
            when_empty: self.when_empty,
            casing: self.casing,
            pellets: self.pellets,
            tracer: self.tracer,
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
    pub casing: Option<Casing>,
    pub pellets: Option<bool>,
    pub tracer: Option<Tracer>,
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
}

impl WeaponKindDef {
    /// The behaviour keys set on the kind itself.
    pub fn own_behaviour(&self) -> WeaponBehaviour {
        WeaponBehaviour {
            ammo: self.ammo,
            when_empty: self.when_empty,
            casing: self.casing,
            pellets: self.pellets,
            tracer: self.tracer,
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
#[serde(rename_all = "snake_case")]
pub enum Tracer {
    Normal,
    Red,
    ArmorPiercing,
    Incendiary,
    Heavy,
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
    pub casing: Option<Casing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pellets: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracer: Option<Tracer>,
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
}

/// A buff a weapon, skill or class names: a buff's name, or a table defining one right there.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum BuffRef {
    Name(String),
    Inline(BuffDef),
}

/// `[buffs.<name>]`: a soldier modifier, starting from a game buff (`like`), with any of the
/// game's buff numbers (`vanilla::BUFF_STATS`).
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct BuffDef {
    pub like: Option<String>,
    /// Shown when it runs out ("<name> elapsed"); the buff's own name unless set.
    pub name: Option<String>,
    pub time: Option<BuffTime>,
    /// false: given again while it is on, it starts over instead of adding a second one.
    pub stack: Option<bool>,
    #[serde(flatten)]
    pub stats: BTreeMap<String, toml::Value>,
}

/// Seconds, or `"lasting"`: on until the battle ends.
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
        if !vanilla::BUFF_STATS.contains(&k.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.{k}: not a buff number; use like, name, time, stack or one of: {}.",
                vanilla::BUFF_STATS.join(", ")
            )));
            ok = false;
            continue;
        }
        match v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
            Some(n) => {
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
    ok.then(|| ResolvedBuff {
        like: def.like.clone(),
        name: def.name.clone().unwrap_or_else(|| name.to_string()),
        time: def.time.clone(),
        stack: def.stack,
        stats,
    })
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

/// Ordnance called in as the battle starts.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionOrdnance {
    pub id: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default = "enemy")]
    pub at: String,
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
            Some(sw),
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
        if !vanilla::CONDITION_PLACES.contains(&o.at.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.ordnance[{i}].at: one of {}.",
                vanilla::CONDITION_PLACES.join(", ")
            )));
            ok = false;
        }
    }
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
    })
}

/// `[conditions]` in a mod's `qm.toml`, checked. Buffs written in place are checked as buffs.
pub fn check_conditions(conditions: &BTreeMap<String, ConditionDef>) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    for (key, def) in conditions {
        let label = format!("conditions.{key}");
        let _ = resolve_condition(&label, key, def, &mut diags);
        for (side, b) in &def.buffs {
            if let BuffRef::Inline(b) = b {
                let _ = resolve_buff(&format!("{label}.buffs.{side}"), key, b, &mut diags);
            }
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
    /// Seconds before it can be used again (the game's: 1800).
    pub cooldown: Option<f64>,
    /// An ordnance of kind artillery, airstrike or drop, called in on a clicked spot.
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
    /// shots, minutes, cooldown, time: added for each rarity tier above the first.
    #[serde(default)]
    pub per_rarity: BTreeMap<String, f64>,
}

/// An ability, checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedAbility {
    /// A game ability's number (1 to 34); none for a new one.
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
    ]
    .iter()
    .filter(|e| **e)
    .count();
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
                "{label}: no ordnance, vehicle or buff, so using it does nothing unless a mod's Lua gives it a use (QM.Abilities)."
            )));
        }
    }
    if effects > 1 {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}: one of ordnance, vehicle or buff per ability."
        )));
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
    })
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
            casing: over.casing.or(self.casing),
            pellets: over.pellets.or(self.pellets),
            tracer: over.tracer.or(self.tracer),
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
}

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
    pub swap: Option<VehicleSwap>,
    /// With variants: how often the vehicle spawns as itself among them (0 unless set).
    pub weight: Option<f64>,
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
}

/// What the game sends in place of a vehicle: one vehicle (or "none"), or several by weight.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum VehicleSwap {
    To(String),
    Weights(BTreeMap<String, u32>),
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
    pub swap: Option<VehicleSwap>,
    pub call_signs: Option<Vec<String>>,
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
    /// Tag (or "none") -> weight; empty when the vehicle is not swapped.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub swap: BTreeMap<String, u32>,
}

impl ResolvedVehicleTweak {
    pub fn is_empty(&self) -> bool {
        self.stats.is_empty()
            && self.scale.is_empty()
            && self.deflect.is_none()
            && self.deflect_behind.is_none()
            && self.swap.is_empty()
    }
}

/// The keys `[vehicles.<tag>]` in qm.toml takes besides a tag.
pub const VEHICLE_GROUPS: &[&str] = &["all", "allied", "axis"];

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
    swap: Option<&VehicleSwap>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> ResolvedVehicleTweak {
    let stat_list = || {
        vanilla::VEHICLE_STATS
            .iter()
            .map(|(n, _, _)| *n)
            .collect::<Vec<_>>()
            .join(", ")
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
        if k == "armor" && !(lo == 1.0 || lo == 2.0) | !(hi == 1.0 || hi == 2.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.stats.armor: 1 (soft-skinned) or 2 (armoured)."
            )));
            continue;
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
        if out.stats.contains_key(k) {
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
        let r = resolve_vehicle_tweak(
            &label,
            tag,
            &t.stats,
            &t.scale,
            t.deflect,
            t.deflect_behind,
            t.swap.as_ref(),
            &mut diags,
        );
        if r.is_empty() && t.call_signs.as_ref().is_none_or(|c| c.is_empty()) {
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

/// A checked faction with every path relative to the mod root (forward slashes) and every
/// string the game shows already worked out.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedFaction {
    pub id: String,
    pub name: String,
    pub replaces: Side,
    pub side_name: Option<String>,
    pub description: Option<String>,
    /// Vanilla unit tag -> frame -> image.
    pub frames: BTreeMap<String, BTreeMap<String, String>>,
    pub weapons: Vec<ResolvedWeapon>,
    pub spawn_swap: BTreeMap<String, String>,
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
    /// Game global -> image.
    pub sprites: BTreeMap<String, String>,
    /// Game global -> the size it is shown at, handed to the `[sprites]` size rules.
    pub sprite_sizes: BTreeMap<String, ResolvedSpriteSize>,
    /// Game global -> sound.
    pub sounds: BTreeMap<String, String>,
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
}

/// An explosion for `QM.Explosions.register`: its id is `<faction id>:<id>`; the numbers use
/// the game's names (`fragRadius`).
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedExplosion {
    pub id: String,
    pub based_on: String,
    pub numbers: BTreeMap<String, f64>,
}

/// The kinds of `[[ordnance]]`: (kind, the game's explosion when left out; none for a drop).
pub const ORDNANCE_KINDS: &[(&str, &str)] = &[
    ("thrown", "frag"),
    ("rifle", "rifle_grenade"),
    ("mortar", "mortar"),
    ("artillery", "artillery"),
    ("airstrike", "bomb"),
    ("drop", ""),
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
    /// `"thrown"`, `"rifle"`, `"mortar"`, `"artillery"`, `"airstrike"` or `"drop"`.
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
    /// What of the game's it stands in for, by name, and for whom: `"allied"`, `"axis"` or
    /// `"both"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub replaces: BTreeMap<String, String>,
    pub shots: Option<u32>,
    pub spread: Option<f64>,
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
    /// `"reskin"` or `"new"`.
    pub mode: String,
    pub based_on: Option<String>,
    pub top: Option<String>,
    pub side: Option<String>,
    pub sounds: Vec<String>,
    /// A game sound global used instead of the faction's own files.
    pub sound_name: Option<String>,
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
    let file: FactionFile = match toml::from_str(text) {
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

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_tag(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Splits `contact12` into `("contact", 12)`.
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
            let r = self.resolve(&g);
            self.in_half = false;
            self.prefix.clear();
            r
        });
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
        let mut buffs = self.shared(|c| c.buffs(f));
        let weapons = self.shared(|c| c.weapons(f));
        let mut known: BTreeSet<String> = vanilla::WEAPONS
            .iter()
            .map(|(t, _)| t.to_string())
            .collect();
        for (w, _, _) in &weapons {
            known.insert(w.tag.clone());
        }

        let frames = self.units(f, side);
        let mut spawn_swap = self.spawn_swap(f, &known);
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
        let weapons: Vec<ResolvedWeapon> = weapons.into_iter().map(|(w, _, _)| w).collect();
        let classes = self.classes(f, side, &known, &mut text);
        let names = self.names(f, side);
        let voices = self.voices(f, side);
        let (mut sprites, sprite_sizes) = self.shared(|c| c.sprites(&f.sprites));
        let grenade_reskins = self.shared(|c| c.ordnance_reskins(f, &mut sprites, &mut text));
        let ranks = self.ranks(f.ranks.as_ref(), side);
        let intro = self.intro(f.intro.as_ref(), side);
        let sounds = self.shared(|c| c.globals_map("sounds", &f.sounds, vanilla::AUDIO_EXTS));
        let vehicles = self.vehicles(f, side);
        let vehicle_variants = self.vehicle_variants(f, side);
        let explosions = self.shared(|c| c.explosions(f));
        let ordnance = self.shared(|c| c.ordnance(f, &explosions));
        let skills = self.skills(f, side, &ordnance);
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
        let abilities = self.shared(|c| c.abilities(f, side, &ordnance));
        let conditions = self.shared(|c| c.conditions(f, side, &ordnance));
        self.mute = was_mute;

        Some(ResolvedFaction {
            id: f.id.clone(),
            name: f.name.trim().to_string(),
            replaces: side,
            side_name: f.side_name.clone(),
            description: f.description.clone(),
            frames,
            weapons,
            spawn_swap,
            pools,
            classes,
            names,
            voices,
            text,
            strings,
            perks,
            abilities,
            conditions,
            buffs: {
                buffs.extend(std::mem::take(&mut self.inline_buffs));
                buffs
            },
            sprites,
            sprite_sizes,
            sounds,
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
                ("impact", g.impact),
                ("skill", g.skill.is_some()),
                ("replaces", g.replaces.is_some()),
                ("sides", g.sides.is_some()),
                ("replaces_frag", g.replaces_frag),
                ("replaces_rifle_grenade", g.replaces_rifle_grenade),
                ("shots", g.shots.is_some()),
                ("spread", g.spread.is_some()),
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
                self.warn(format!(
                    "{label}: a reskin changes how {} looks and reads; {} {} left out (the game shows no grenade name, so put it in the description).",
                    game.what,
                    ignored.join(", "),
                    if ignored.len() == 1 { "is" } else { "are" }
                ));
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
            let label = format!("explosions[{i}] ({})", e.id);
            if !is_local_id(&e.id) {
                self.error(format!(
                    "{label}: id must use only lowercase letters, digits and underscores."
                ));
                continue;
            }
            if !seen.insert(e.id.clone()) {
                self.error(format!("{label}: another explosion has this id."));
                continue;
            }
            let based_on = e.based_on.clone().unwrap_or_else(|| "frag".to_string());
            if vanilla::explosion_preset(&based_on).is_none() {
                self.error(format!(
                    "{label}: based_on \"{based_on}\" is not one of the game's explosions; use one of: {}.",
                    vanilla::EXPLOSION_PRESETS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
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
            out.push(ResolvedExplosion {
                id: format!("{}:{}", f.id, e.id),
                based_on,
                numbers,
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
                    "{label}: kind must be \"thrown\" (a hand grenade), \"rifle\" (a rifle grenade), \"mortar\", \"artillery\", \"airstrike\" or \"drop\", not \"{kind}\"."
                ));
                continue;
            };
            let is_drop = kind == "drop";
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
                if !is_drop {
                    self.warn(format!(
                        "{label}: contents are for a drop; they are left out."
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
            let thrown_or_rifle = kind == "thrown" || kind == "rifle";
            let sprite = match &g.sprite {
                Some(s) => match self.file(&format!("{label}.sprite"), s, vanilla::IMAGE_EXTS) {
                    Some(p) => Some(p),
                    None => continue,
                },
                None if thrown_or_rifle => {
                    self.error(format!(
                        "{label}: a {kind} grenade needs a sprite, the image it flies as."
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
            } else if g.shots.is_some() || g.spread.is_some() {
                self.warn(format!(
                    "{label}: shots and spread are for a mortar, artillery or an air strike; a {kind} grenade is one at a time."
                ));
            }
            if g.spread.is_some_and(|v| !v.is_finite() || v < 0.0) {
                self.error(format!("{label}: spread can't be negative."));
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
            } else if let Some((_, tag)) = vanilla::explosion_preset(&wanted) {
                tag.to_string()
            } else if vanilla::GAME_EFFECTS.contains(&wanted.as_str()) {
                // One of the game's own grenade effects (smoke, fire, ...), by name.
                wanted.clone()
            } else {
                self.error(format!(
                    "{label}: explosion \"{wanted}\" is not an explosion of this faction, one of the game's ({}), or one of its grenade effects ({}).",
                    vanilla::EXPLOSION_PRESETS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "),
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
            if g.speed.is_some() && !thrown_or_rifle {
                self.warn(format!(
                    "{label}: speed is for a thrown or rifle grenade; a {kind} has none. It is left out."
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
                    "{label}: wall_immune, wall_pass, wall_pass_range and scatter are for a thrown or rifle grenade; a {kind} has none. They are left out."
                ));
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
                speed: if thrown_or_rifle { g.speed } else { None },
                replaces: targets,
                shots: if thrown_or_rifle { None } else { g.shots },
                spread: if thrown_or_rifle || is_drop {
                    None
                } else {
                    g.spread
                },
                plane,
                contents,
                wall_immune: g.wall_immune.filter(|_| thrown_or_rifle),
                wall_pass: g.wall_pass.filter(|_| thrown_or_rifle),
                wall_pass_range: g.wall_pass_range.filter(|_| thrown_or_rifle),
                scatter: g.scatter.filter(|_| thrown_or_rifle),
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
                if !["allies", "enemies", "all"].contains(&t.as_str()) {
                    self.error(format!(
                        "{label}.buff_targets is \"allies\", \"enemies\" or \"all\"."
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
            });
        }
        out
    }

    fn units(&mut self, f: &FactionFile, side: Side) -> BTreeMap<String, BTreeMap<String, String>> {
        let mut by_variant: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (variant, def) in &f.units {
            if vanilla::variant_tag(side, variant).is_none() {
                let valid: Vec<&str> = vanilla::variants(side).iter().map(|(v, _)| *v).collect();
                self.error(format!(
                    "units.{variant}: the {} have no \"{variant}\" unit; use one of: {}.",
                    side.label(),
                    valid.join(", ")
                ));
                continue;
            }
            let known = vanilla::frames(side, variant);
            let mut frames: BTreeMap<String, String> = BTreeMap::new();
            if let Some(folder) = &def.folder {
                if let Some(dir) = self.folder(&format!("units.{variant}.folder"), folder) {
                    let mut ignored: Vec<String> = Vec::new();
                    for (name, path) in self.list_dir(&dir) {
                        if !vanilla::IMAGE_EXTS.contains(&ext_of(&name).as_str()) {
                            continue;
                        }
                        let stem = stem_of(&name);
                        match known.iter().find(|k| k.eq_ignore_ascii_case(stem)) {
                            Some(frame) => {
                                frames.insert(frame.to_string(), path);
                            }
                            None => ignored.push(name),
                        }
                    }
                    if !ignored.is_empty() {
                        self.warn(format!(
                            "units.{variant}: these files don't match a frame and are ignored: {}.",
                            ignored.join(", ")
                        ));
                    }
                }
            }
            for (frame, raw) in &def.frames {
                if !known.contains(&frame.as_str()) {
                    self.error(format!(
                        "units.{variant}.frames: \"{frame}\" is not a frame this unit has."
                    ));
                    continue;
                }
                if let Some(path) = self.file(
                    &format!("units.{variant}.frames.{frame}"),
                    raw,
                    vanilla::IMAGE_EXTS,
                ) {
                    frames.insert(frame.clone(), path);
                }
            }
            by_variant.insert(variant.clone(), frames);
        }

        // copy_from fills gaps from another variant's faction frames (one level, no chains).
        let snapshot = by_variant.clone();
        for (variant, def) in &f.units {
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
            let Some(source) = snapshot.get(src) else {
                self.error(format!(
                    "units.{variant}.copy_from: \"{src}\" has no [units.{src}] section to copy from."
                ));
                continue;
            };
            let known = vanilla::frames(side, variant);
            if let Some(target) = by_variant.get_mut(variant) {
                for (frame, path) in source {
                    if known.contains(&frame.as_str()) && !target.contains_key(frame) {
                        target.insert(frame.clone(), path.clone());
                    }
                }
            }
        }

        let mut out = BTreeMap::new();
        for (variant, frames) in by_variant {
            let total = vanilla::frames(side, &variant).len();
            let missing = total.saturating_sub(frames.len());
            if frames.is_empty() {
                self.warn(format!(
                    "units.{variant}: no frames found, so this unit stays vanilla."
                ));
            } else if missing > 0 {
                let have: BTreeSet<&str> = frames.keys().map(|s| s.as_str()).collect();
                let list: Vec<&str> = vanilla::frames(side, &variant)
                    .into_iter()
                    .filter(|f| !have.contains(f))
                    .collect();
                self.info(format!(
                    "units.{variant}: {missing} of {total} frames keep the vanilla image: {}.",
                    list.join(", ")
                ));
            }
            if let Some(tag) = vanilla::variant_tag(side, &variant) {
                out.insert(tag.to_string(), frames);
            }
        }
        out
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
                    (Vec::new(), Some(s.clone()))
                }
                Some(s) => (
                    self.numbered(&format!("{label}.sound"), s, vanilla::AUDIO_EXTS),
                    None,
                ),
                None => (Vec::new(), None),
            };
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
                    mode: mode.to_string(),
                    based_on,
                    top,
                    side: side_img,
                    sounds,
                    sound_name,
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
            let known = if v == "none" || v == "pzExplosion" {
                Some(v.clone())
            } else if let Some((_, game)) = vanilla::explosion_preset(&v) {
                Some(game.to_string())
            } else if f.explosions.iter().any(|e| e.id == v) {
                // The faction's explosions are registered under the faction's id.
                Some(format!("{}:{v}", f.id))
            } else {
                None
            };
            match known {
                Some(k) => b.vehicle_burst = Some(k),
                None => {
                    self.error(format!(
                        "{label}.vehicle_burst: \"{v}\" is not one of the game's explosions ({}, pzExplosion), an [[explosions]] id of this faction, or \"none\".",
                        vanilla::EXPLOSION_PRESETS
                            .iter()
                            .map(|(n, _)| *n)
                            .collect::<Vec<_>>()
                            .join(", ")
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
                Some(o) if o.kind.as_deref().is_some_and(|k| k != "thrown" && k != "rifle") => {
                    self.error(format!(
                        "{label}.fires: [[ordnance]] {id} is kind = \"{}\"; a weapon fires a thrown one (lobbed; impact = true makes it go off where it lands) or a rifle one (flies flat, as a rifle grenade).",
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
                let armour = key
                    .strip_prefix("armor_")
                    .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
                let vehicle = vanilla::vehicles(Side::Allied).contains(&key.as_str())
                    || vanilla::vehicles(Side::Axis).contains(&key.as_str());
                if !armour && !vehicle && !self.variant_ids.contains(&key) {
                    if !is_tag(&key) || key.starts_with("armor_") {
                        self.error(format!(
                            "{label}.vehicle_damage.{key}: a key is an armour level (armor_0, armor_1, armor_2), a game vehicle's tag (sherman, puma, ...) or a vehicle variant's id."
                        ));
                        continue;
                    }
                    self.warn(format!(
                        "{label}.vehicle_damage.{key}: not an armour level, a game vehicle or one of this faction's vehicle variants; it has to be a variant another mod adds."
                    ));
                }
                if self.dice_ok(&format!("{label}.vehicle_damage.{key}"), d, false) {
                    kept.insert(key, d);
                }
            }
            b.vehicle_damage = (!kept.is_empty()).then_some(kept);
        }
        b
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
            if let Some(icon) = &def.icon {
                r.icon = self.file(&format!("{label}.icon"), icon, vanilla::IMAGE_EXTS);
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
                    Some(g) if ["artillery", "airstrike", "drop"].contains(&g.kind.as_str()) => {
                        o.id = full;
                    }
                    Some(g) => {
                        self.error(format!(
                            "{label}.ordnance[{i}]: \"{}\" is a {} ordnance; a condition calls in artillery, an air strike or a drop.",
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
        out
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
            if let Some(o) = &def.ordnance {
                let full = format!("{}:{o}", f.id);
                match ordnance.iter().find(|g| g.id == full) {
                    Some(g) if ["artillery", "airstrike", "drop"].contains(&g.kind.as_str()) => {
                        r.ordnance = Some(full);
                    }
                    Some(g) => {
                        self.error(format!(
                            "{label}.ordnance: \"{o}\" is a {} ordnance; an ability calls in artillery, an air strike or a drop.",
                            g.kind
                        ));
                        continue;
                    }
                    None if o.contains(':') => {
                        self.warn(format!(
                            "{label}.ordnance: \"{o}\" is not this faction's; it has to be one a mod's Lua registers (artillery, an air strike or a drop)."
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
                    if !vanilla::is_game_item(t) {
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
            self.error("classes: only the Allied side has player classes; remove [classes] or set replaces = \"allied\".");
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
        if side == Side::Axis
            && (n.french.is_some() || n.vehicles.is_some() || n.vehicles_file.is_some())
        {
            self.warn("names: on the axis side only the soldier names are used (for the German commander); french and vehicles are ignored.");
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
        let french = n
            .french
            .as_ref()
            .and_then(|p| self.name_pool("names.french", p));
        let vehicles = self.name_list("names.vehicles", &n.vehicles, &n.vehicles_file);
        Some(ResolvedNames {
            soldiers,
            french,
            vehicles,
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
            let pools = numbered
                .into_iter()
                .map(|(k, mut v)| {
                    v.sort();
                    (k, v.into_iter().map(|(_, p)| p).collect())
                })
                .collect();
            out.push(ResolvedVoiceDir {
                vanilla_dir: format!("sounds/vo/{vanilla_dir}"),
                fill_missing: fill,
                exact,
                pools,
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

    /// `[sprites]`: the image files, and the sizes and places of the entries that give one.
    fn sprites(
        &mut self,
        map: &BTreeMap<String, SpriteEntry>,
    ) -> (
        BTreeMap<String, String>,
        BTreeMap<String, ResolvedSpriteSize>,
    ) {
        let mut files = BTreeMap::new();
        let mut sizes = BTreeMap::new();
        for (global, entry) in map {
            if !is_identifier(global) {
                self.error(format!(
                    "sprites: \"{global}\" is not a valid game global name."
                ));
                continue;
            }
            let label = format!("sprites.{global}");
            let file = match entry.file() {
                Some(raw) => match self.file(&label, raw, vanilla::IMAGE_EXTS) {
                    Some(p) => Some(p),
                    None => continue,
                },
                None => None,
            };
            if let SpriteEntry::Table(t) = entry {
                let set = usize::from(t.size.is_some())
                    + usize::from(t.scale.is_some())
                    + usize::from(t.like.is_some());
                if set > 1 {
                    self.error(format!("{label}: give one of size, scale and like."));
                    continue;
                }
                let placed = t.offset.is_some()
                    || t.rotate.is_some()
                    || t.flip.is_some()
                    || t.draw_size.is_some();
                if set == 0 && !placed && file.is_none() {
                    self.error(format!("{label}: needs a file, a size or a place (offset, rotate, flip, draw_size)."));
                    continue;
                }
                let good = |n: f64| n.is_finite() && n > 0.0;
                if t.size.is_some_and(|[w, h]| !good(w) || !good(h))
                    || t.scale.is_some_and(|k| !good(k))
                    || t.draw_size.is_some_and(|[w, h]| !good(w) || !good(h))
                {
                    self.error(format!("{label}: sizes and scales must be more than 0."));
                    continue;
                }
                if let Some(like) = &t.like {
                    if !is_identifier(like) || like == global {
                        self.error(format!("{label}: like must name another image."));
                        continue;
                    }
                }
                if t.offset
                    .is_some_and(|[x, y]| !x.is_finite() || !y.is_finite())
                    || t.rotate.is_some_and(|r| !r.is_finite())
                {
                    self.error(format!("{label}: offset and rotate must be numbers."));
                    continue;
                }
                if let Some(flip) = &t.flip {
                    if !SPRITE_FLIPS.contains(&flip.as_str()) {
                        self.error(format!(
                            "{label}: flip is \"x\", \"y\" or \"xy\", not \"{flip}\"."
                        ));
                        continue;
                    }
                }
                if set == 1 || placed {
                    sizes.insert(
                        global.clone(),
                        ResolvedSpriteSize {
                            size: t.size,
                            scale: t.scale,
                            like: t.like.clone(),
                            offset: t.offset,
                            rotate: t.rotate,
                            flip: t.flip.clone(),
                            draw_size: t.draw_size,
                        },
                    );
                }
            }
            if let Some(p) = file {
                files.insert(global.clone(), p);
            }
        }
        (files, sizes)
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
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, v) in f.vehicle_variants.iter().enumerate() {
            let label = format!("vehicle_variants[{i}] ({})", v.id);
            if !vanilla::vehicles(side).contains(&v.of.as_str()) {
                if vanilla::vehicles(side.other()).contains(&v.of.as_str()) {
                    self.error(format!(
                        "{label}.of: \"{}\" belongs to the {}; a faction's variants are of its own side's vehicles.",
                        v.of,
                        side.other().label()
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
                if let Some(p) =
                    self.file(&format!("{label}.parts.{suffix}"), raw, vanilla::IMAGE_EXTS)
                {
                    parts.insert(suffix.clone(), p);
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
            let tweak = resolve_vehicle_tweak(
                &label,
                &v.of,
                &v.stats,
                &v.scale,
                v.deflect,
                v.deflect_behind,
                None,
                &mut diags,
            );
            for d in diags {
                self.report(d);
            }
            out.push(ResolvedVehicleVariant {
                of: v.of.clone(),
                id: v.id.clone(),
                weight,
                name: v.name.clone(),
                parts,
                debris,
                call_signs,
                tweak,
            });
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
                        "{label}: \"{tag}\" belongs to the {}; a faction can only reskin its own side's vehicles.",
                        side.other().label()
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
                if let Some(p) =
                    self.file(&format!("{label}.parts.{suffix}"), raw, vanilla::IMAGE_EXTS)
                {
                    parts.insert(format!("{tag}{suffix}"), p);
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
                match vanilla::vehicle_spawner(tag) {
                    Some(f) => Some(f.to_string()),
                    None => {
                        self.warn(format!("{label}: call signs only work for Allied vehicles that have them; \"{tag}\" has none."));
                        None
                    }
                }
            };
            let mut diags = Vec::new();
            let tweak = resolve_vehicle_tweak(
                &label,
                tag,
                &v.stats,
                &v.scale,
                v.deflect,
                v.deflect_behind,
                v.swap.as_ref(),
                &mut diags,
            );
            for d in diags {
                self.report(d);
            }
            if v.weight.is_some_and(|w| w < 0.0) {
                self.error(format!("{label}.weight: no less than 0."));
            }
            if parts.is_empty()
                && debris.is_empty()
                && v.name.is_none()
                && call_signs.is_empty()
                && tweak.is_empty()
                && v.weight.is_none()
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

#[cfg(test)]
mod tests;
