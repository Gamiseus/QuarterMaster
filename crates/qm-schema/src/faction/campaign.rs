//! The `where` block: where something happens, by the game mode, and in the Campaign by its
//! step (`player.gainz`, one per battle won) and the sector that step is in. Shared by every
//! table that takes it (battle conditions first).

use super::maps::Snow;
use super::vanilla;
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `where = { modes, not_modes, steps, sectors, not_in }` as written.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Where {
    /// The game modes it holds in, by `QM.Mode.name()`: `campaign`, `mazocore`, `classic`, `rush`, `trench`,
    /// `hasty`, `close_protection`, `special_operation`, `proper_planning`, `last_stand`,
    /// `airborne_challenge`, or `event` (any special event) and `event:<name>` (one). Leave it
    /// out for every mode.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<String>,
    /// Game modes it never holds in, named as in `modes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_modes: Vec<String>,
    /// `[from, to]`: the Campaign steps it holds in, both included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<[i64; 2]>,
    /// The sectors it holds in, by number or name: a list, or a table of sector -> `"always"`
    /// or a weight there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sectors: Option<WhereSectors>,
    /// Sectors it never holds in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_in: Vec<SectorRef>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum WhereSectors {
    List(Vec<SectorRef>),
    Table(BTreeMap<String, SectorRule>),
}

/// A sector by its number (from 1) or its name (`omaha_beach`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SectorRef {
    Number(i64),
    Name(String),
}

/// A sector's entry in the table form: `"always"`, or a weight.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SectorRule {
    Weight(f64),
    Word(String),
}

/// What a sector the block names does there.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SectorPick {
    /// Listed: as everywhere it holds.
    Listed(bool),
    /// `"always"`.
    Always(&'static str),
    /// A weight of its own there.
    Weight(f64),
}

/// A `where` block, checked: sectors by number.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedWhere {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_modes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<[u32; 2]>,
    /// Sector number (as a string, for Lua's table) -> what it does there. Empty: every sector.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sectors: BTreeMap<String, SectorPick>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_in: Vec<u32>,
}

impl ResolvedWhere {
    /// The sectors where it is always drawn.
    pub fn always(&self) -> Vec<u32> {
        self.sectors
            .iter()
            .filter(|(_, p)| matches!(p, SectorPick::Always(_)))
            .filter_map(|(k, _)| k.parse().ok())
            .collect()
    }
}

/// A sector by number or name, or an error naming the sectors.
fn sector(label: &str, s: &SectorRef, diags: &mut Vec<ManifestDiagnostic>) -> Option<u32> {
    let n = match s {
        SectorRef::Number(n) => u32::try_from(*n)
            .ok()
            .filter(|n| (1..=vanilla::SECTORS.len() as u32).contains(n)),
        SectorRef::Name(name) => vanilla::sector_number(name),
    };
    if n.is_none() {
        let shown = match s {
            SectorRef::Number(n) => n.to_string(),
            SectorRef::Name(name) => format!("\"{name}\""),
        };
        diags.push(ManifestDiagnostic::error(format!(
            "{label}: {shown} is not a Campaign sector: a number from 1 to {} or a name ({}).",
            vanilla::SECTORS.len(),
            vanilla::SECTORS
                .iter()
                .map(|s| s.0)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    n
}

/// Checks a `where` block. None when it has an error.
pub fn resolve_where(
    label: &str,
    w: &Where,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedWhere> {
    let mut ok = true;
    let mut out = ResolvedWhere::default();
    for (key, list, to) in [
        ("modes", &w.modes, &mut out.modes),
        ("not_modes", &w.not_modes, &mut out.not_modes),
    ] {
        for m in list {
            let lower = m.to_ascii_lowercase();
            let known = vanilla::MODES.contains(&lower.as_str())
                || lower.strip_prefix("event:").is_some_and(|e| !e.is_empty());
            if !known {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.{key}: \"{m}\" is not a game mode: one of {}, or \"event:<name>\" for one special event.",
                    vanilla::MODES.join(", ")
                )));
                ok = false;
            } else {
                to.push(lower);
            }
        }
    }
    if out.modes.iter().any(|m| out.not_modes.contains(m)) {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}: a mode is in both modes and not_modes."
        )));
        ok = false;
    }
    let campaign_keys = w.steps.is_some() || w.sectors.is_some() || !w.not_in.is_empty();
    if campaign_keys && !out.modes.is_empty() && !out.modes.iter().any(|m| m == "campaign") {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: steps, sectors and not_in hold only in the Campaign, and modes leaves the Campaign out, so it never holds."
        )));
    }
    if let Some([from, to]) = w.steps {
        if from < 1 || to < from {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.steps: [from, to] with 1 <= from <= to (the Campaign's first battle is step 1)."
            )));
            ok = false;
        } else {
            let last = vanilla::SECTORS.last().map_or(333, |s| s.1);
            if from > i64::from(last) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{label}.steps: the Campaign's last sector starts at step {last}; a step past it comes only in a long Campaign."
                )));
            }
            out.steps = Some([from as u32, to.min(u32::MAX as i64) as u32]);
        }
    }
    match &w.sectors {
        Some(WhereSectors::List(list)) => {
            if list.is_empty() {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.sectors: name at least one sector, or leave it out for every sector."
                )));
                ok = false;
            }
            for s in list {
                match sector(&format!("{label}.sectors"), s, diags) {
                    Some(n) => {
                        out.sectors.insert(n.to_string(), SectorPick::Listed(true));
                    }
                    None => ok = false,
                }
            }
        }
        Some(WhereSectors::Table(t)) => {
            if t.is_empty() {
                diags.push(ManifestDiagnostic::error(format!(
                    "{label}.sectors: name at least one sector, or leave it out for every sector."
                )));
                ok = false;
            }
            for (k, rule) in t {
                let at = format!("{label}.sectors.{k}");
                let s = match k.parse::<i64>() {
                    Ok(n) => SectorRef::Number(n),
                    Err(_) => SectorRef::Name(k.clone()),
                };
                let Some(n) = sector(&at, &s, diags) else {
                    ok = false;
                    continue;
                };
                let pick = match rule {
                    SectorRule::Word(w) if w == "always" => SectorPick::Always("always"),
                    SectorRule::Weight(x) if x.is_finite() && *x >= 0.0 => SectorPick::Weight(*x),
                    _ => {
                        diags.push(ManifestDiagnostic::error(format!(
                            "{at}: \"always\", or a weight there (0 or more)."
                        )));
                        ok = false;
                        continue;
                    }
                };
                out.sectors.insert(n.to_string(), pick);
            }
        }
        None => {}
    }
    for s in &w.not_in {
        match sector(&format!("{label}.not_in"), s, diags) {
            Some(n) => {
                if out.sectors.contains_key(&n.to_string()) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{label}.not_in: sector {n} is in sectors too."
                    )));
                    ok = false;
                }
                out.not_in.push(n);
            }
            None => ok = false,
        }
    }
    if let (Some([from, to]), false) = (out.steps, out.sectors.is_empty()) {
        let reach: Vec<u32> = (1..=vanilla::SECTORS.len() as u32)
            .filter(|n| {
                let (_, first, last) = vanilla::SECTORS[*n as usize - 1];
                first <= to && last.is_none_or(|l| l >= from)
            })
            .collect();
        if !out
            .sectors
            .keys()
            .filter_map(|k| k.parse::<u32>().ok())
            .any(|n| reach.contains(&n))
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{label}: none of its sectors has a step from {from} to {to}, so it never holds."
            )));
        }
    }
    ok.then_some(out)
}

/// More than three entries always drawn in one sector: the first three are, with a warning.
pub fn check_always<'a>(
    what: &str,
    entries: impl IntoIterator<Item = (&'a str, &'a ResolvedWhere)>,
) -> Vec<ManifestDiagnostic> {
    let mut by_sector: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for (key, w) in entries {
        for n in w.always() {
            by_sector.entry(n).or_default().push(key);
        }
    }
    by_sector
        .into_iter()
        .filter(|(_, keys)| keys.len() > 3)
        .map(|(n, keys)| {
            ManifestDiagnostic::warning(format!(
                "{what}: {} are always drawn in sector {n} ({}); a battle has three, so only the first three are.",
                keys.join(", "),
                vanilla::SECTORS[n as usize - 1].0
            ))
        })
        .collect()
}

/// The game's Campaign: the step that wins the war, and the day it is lost on.
pub const VANILLA_LENGTH: i64 = 333;

/// The longest Campaign `length` and `days` take.
pub const MAX_LENGTH: i64 = 3330;

/// How far ahead of the days the game lets the steps run (`postMissionAdmin`: at most 10 days
/// ahead, and the step won on the battle's day).
pub const STEPS_AHEAD: i64 = 11;

/// `[campaign]`: the Campaign's maps, and its snow.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignDef {
    /// The step that wins the war (the game's: 333). The game's checks by step then read the
    /// matching step of the game's Campaign.
    pub length: Option<i64>,
    /// The day the war is lost on (the game's: 333). Unset: the same as `length`.
    pub days: Option<i64>,
    /// Every map's snow ([`Snow`]). Unset: the game's chance (some Hurtgen Forest maps, half
    /// the Ardennes').
    pub snow: Option<Snow>,
    /// The maps of the Campaign's steps.
    #[serde(default)]
    pub maps: Vec<MapDef>,
}

/// One `[[campaign.maps]]` entry: where in the Campaign it holds, the game's builder that makes
/// the map, and what else holds there.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDef {
    pub r#where: Option<Where>,
    /// One of `vanilla::MAP_BUILDERS`.
    pub builder: Option<String>,
    /// Its chance against other entries that hold at the same step (1 unless set).
    pub weight: Option<f64>,
    pub snow: Option<Snow>,
    /// Game image -> an image shown while the map holds.
    #[serde(default)]
    pub sprites: BTreeMap<String, super::SpriteEntry>,
}

/// `[campaign]`, checked. Sprite files as written (a faction's become full paths).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResolvedCampaign {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snow: Option<Snow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<ResolvedMap>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedMap {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<ResolvedWhere>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snow: Option<Snow>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sprites: BTreeMap<String, super::ResolvedConditionSprite>,
}

/// Checks `[campaign]`. None when it has an error. A builder is one of the game's or a map
/// type's id: `types` are the keys of the same file's `[map_types]` (`qm.toml`), and a name with
/// a colon (`<mod>:<key>`) is taken as another mod's. With `types` None (a faction) a name in
/// `own` (the keys of `[map_types]` in the same mod's `qm.toml`) is known, and any other name is
/// taken as a map type's key, with a warning.
pub fn resolve_campaign(
    label: &str,
    def: &CampaignDef,
    types: Option<&[String]>,
    own: &[String],
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<ResolvedCampaign> {
    let mut ok = true;
    let (length, days) = match resolve_length(label, def, diags) {
        Some(v) => v,
        None => {
            ok = false;
            (None, None)
        }
    };
    let mut out = ResolvedCampaign {
        length,
        days,
        snow: def.snow,
        maps: Vec::new(),
    };
    for (i, m) in def.maps.iter().enumerate() {
        let at = format!("{label}.maps[{i}]");
        let r#where = match &m.r#where {
            Some(w) => match resolve_where(&format!("{at}.where"), w, diags) {
                Some(w) => Some(w),
                None => {
                    ok = false;
                    continue;
                }
            },
            None => None,
        };
        if let Some(b) = &m.builder {
            let builders = || {
                vanilla::MAP_BUILDERS
                    .iter()
                    .map(|b| b.0)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let known = vanilla::map_builder(b).is_some()
                || b.contains(':')
                || types.unwrap_or(own).iter().any(|k| k == b);
            if !known {
                match types {
                    Some(_) => {
                        diags.push(ManifestDiagnostic::error(format!(
                            "{at}.builder: \"{b}\" is not one of the game's map builders ({}) nor a key of [map_types]; another mod's map type is \"<mod id>:<key>\".",
                            builders()
                        )));
                        ok = false;
                    }
                    None => diags.push(ManifestDiagnostic::warning(format!(
                        "{at}.builder: \"{b}\" is not one of the game's map builders ({}); it is taken as a map type's key ([map_types] in a qm.toml), and the game's map is built where there is none.",
                        builders()
                    ))),
                }
            }
        }
        if m.weight.is_some_and(|w| !w.is_finite() || w < 0.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.weight: 0 or more."
            )));
            ok = false;
        }
        if m.weight.is_some() && m.builder.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: weight picks between builders; an entry without a builder holds wherever its where block does."
            )));
        }
        if m.builder.is_none() && m.snow.is_none() && m.sprites.is_empty() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: gives no builder, snow or sprites, so it does nothing."
            )));
        }
        let Some(sprites) = super::resolve_held_sprites(&at, "the map", &m.sprites, diags) else {
            ok = false;
            continue;
        };
        out.maps.push(ResolvedMap {
            r#where,
            builder: m.builder.clone(),
            weight: m.weight,
            snow: m.snow,
            sprites,
        });
    }
    if ok {
        diags.extend(check_map_overlaps(label, &out.maps));
    }
    ok.then_some(out)
}

/// `length` and `days`, checked: (length, days) as written, or None on an error.
#[allow(clippy::type_complexity)]
fn resolve_length(
    label: &str,
    def: &CampaignDef,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<(Option<u32>, Option<u32>)> {
    let mut ok = true;
    if let Some(l) = def.length {
        if !(2..=MAX_LENGTH).contains(&l) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.length: the step that wins the war, from 2 to {MAX_LENGTH} (the game's is {VANILLA_LENGTH})."
            )));
            ok = false;
        }
    }
    if let Some(d) = def.days {
        if !(1..=MAX_LENGTH).contains(&d) {
            diags.push(ManifestDiagnostic::error(format!(
                "{label}.days: the day the war is lost on, from 1 to {MAX_LENGTH} (the game's is {VANILLA_LENGTH})."
            )));
            ok = false;
        }
    }
    if !ok {
        return None;
    }
    let length = def.length.unwrap_or(VANILLA_LENGTH);
    let days = def.days.unwrap_or(length);
    if def.days.is_some() && days + STEPS_AHEAD <= length {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}.days: the war can't be won: the steps run at most {} ahead of the days, so step {length} comes after day {days}.",
            STEPS_AHEAD - 1
        )));
    }
    // The game's step each step stands for, as QM.Campaign.vanillaStep has it.
    let stands_for = |s: i64| {
        let part = (s - 1) as f64 * (VANILLA_LENGTH - 1) as f64 / (length - 1) as f64;
        (1 + (part + 0.5).floor() as i64).max(2)
    };
    let missing: Vec<&str> = vanilla::SECTORS
        .iter()
        .filter(|(_, from, to)| {
            *from > 1
                && !(2..=length)
                    .map(stands_for)
                    .any(|v| v >= i64::from(*from) && to.is_none_or(|t| v <= i64::from(t)))
        })
        .map(|(name, ..)| *name)
        .collect();
    if !missing.is_empty() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}.length: {length} steps are too few for every sector. These never come: {}.",
            missing.join(", ")
        )));
    }
    Some((def.length.map(|l| l as u32), def.days.map(|d| d as u32)))
}

/// Two entries with a builder that are both "always" in one sector: the later one is taken.
fn check_map_overlaps(label: &str, maps: &[ResolvedMap]) -> Vec<ManifestDiagnostic> {
    let mut by_sector: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, m) in maps.iter().enumerate() {
        if m.builder.is_none() {
            continue;
        }
        for n in m
            .r#where
            .as_ref()
            .map(ResolvedWhere::always)
            .unwrap_or_default()
        {
            by_sector.entry(n).or_default().push(i);
        }
    }
    by_sector
        .into_iter()
        .filter(|(_, list)| list.len() > 1)
        .map(|(n, list)| {
            ManifestDiagnostic::warning(format!(
                "{label}.maps: entries {} are all \"always\" in sector {n} ({}); the last one is taken.",
                list.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "),
                vanilla::SECTORS[n as usize - 1].0
            ))
        })
        .collect()
}

#[cfg(test)]
mod length_tests {
    use super::*;
    use crate::manifest::DiagnosticSeverity;

    fn check(toml_text: &str) -> (Option<ResolvedCampaign>, Vec<ManifestDiagnostic>) {
        let def: CampaignDef = toml::from_str(toml_text).unwrap();
        let mut diags = Vec::new();
        let r = resolve_campaign("[campaign]", &def, Some(&[]), &[], &mut diags);
        (r, diags)
    }

    #[test]
    fn length_and_days() {
        let (r, d) = check("length = 200\ndays = 220");
        let r = r.unwrap();
        assert_eq!((r.length, r.days), (Some(200), Some(220)));
        assert!(d.is_empty(), "{d:?}");
        // Unset: nothing written, the game's.
        let (r, _) = check("snow = true");
        let r = r.unwrap();
        assert_eq!((r.length, r.days), (None, None));
    }

    #[test]
    fn out_of_range_is_an_error() {
        for bad in ["length = 1", "length = 99999", "days = 0"] {
            let (r, d) = check(bad);
            assert!(r.is_none(), "{bad}");
            assert!(
                d.iter().any(|x| x.severity == DiagnosticSeverity::Error),
                "{bad}: {d:?}"
            );
        }
    }

    #[test]
    fn a_war_that_cant_be_won_and_a_short_one_warn() {
        let (r, d) = check("length = 200\ndays = 150");
        assert!(r.is_some());
        assert!(
            d.iter().any(|x| x.message.contains("can't be won")),
            "{d:?}"
        );
        // Ten days ahead and the battle's own step: just winnable.
        let (_, d) = check("length = 200\ndays = 190");
        assert!(d.is_empty(), "{d:?}");
        let (_, d) = check("length = 95");
        assert!(
            d[0].message.ends_with("These never come: aure_valley."),
            "{d:?}"
        );
        assert!(check("length = 96").1.is_empty());
    }
}
