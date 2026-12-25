//! Which mod owns which save field (Phase E D84).
//!
//! The game keeps its save in the `player` table and writes all of it. A mod that sets
//! `player.<field> = ...` therefore leaves that field in every save, also after the mod is
//! removed. This registry lists those fields with the mods that write them, from the same
//! index the semantic checks use. A field the game's own code sets is never listed, and
//! neither are QuarterMaster's own keys.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Save field -> the mods that write it, sorted. Built once per simulation.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFieldRegistry {
    pub fields: BTreeMap<String, Vec<String>>,
}

/// Keys QuarterMaster itself keeps in a save (the faction marker and the stamp); the game's
/// loader cleans those up on its own.
pub fn is_own_key(field: &str) -> bool {
    field.starts_with("qm") || field.starts_with("_qm")
}

impl SaveFieldRegistry {
    pub(crate) fn from_owners(owners: BTreeMap<String, BTreeSet<String>>) -> Self {
        Self {
            fields: owners
                .into_iter()
                .filter(|(field, mods)| !is_own_key(field) && !mods.is_empty())
                .map(|(field, mods)| (field, mods.into_iter().collect()))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The mods that write `field`; empty when no mod does.
    pub fn owners(&self, field: &str) -> &[String] {
        self.fields.get(field).map_or(&[], Vec::as_slice)
    }

    /// The mod that alone writes `field`.
    pub fn single_owner(&self, field: &str) -> Option<&str> {
        match self.owners(field) {
            [only] => Some(only.as_str()),
            _ => None,
        }
    }

    /// Mod -> the fields it writes, sorted: the `fields` of a save stamp (D85).
    pub fn by_mod(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (field, mods) in &self.fields {
            for m in mods {
                out.entry(m.clone()).or_default().push(field.clone());
            }
        }
        out
    }
}

/// What a save holds from mods that are not in a profile, from the save's stamp.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftoverFields {
    /// Absent mods with at least one field in the save, sorted.
    pub mods: Vec<String>,
    /// Every field of an absent mod that is in the save, sorted.
    pub fields: Vec<String>,
    /// The fields Clean up may remove: in the save, and every mod the stamp lists for the
    /// field is absent and it lists exactly one (D86). Sorted.
    pub cleanable: Vec<String>,
    /// Leftover field -> the mods the stamp lists for it.
    #[serde(default)]
    pub owners: BTreeMap<String, Vec<String>>,
}

impl LeftoverFields {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// The leftovers of one save. `stamp_fields` is the save stamp's mod -> fields, `in_save`
/// says whether the save's root table has a key, and `enabled` whether a mod is in the
/// profile (by id, ignoring case).
pub fn leftovers(
    stamp_fields: &BTreeMap<String, Vec<String>>,
    in_save: impl Fn(&str) -> bool,
    enabled: impl Fn(&str) -> bool,
) -> LeftoverFields {
    // Field -> every mod the stamp lists for it.
    let mut writers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (m, fields) in stamp_fields {
        for f in fields {
            writers.entry(f.as_str()).or_default().push(m.as_str());
        }
    }
    let mut out = LeftoverFields::default();
    let mut mods: BTreeSet<&str> = BTreeSet::new();
    for (field, owners) in &writers {
        if is_own_key(field) || !in_save(field) || owners.iter().any(|m| enabled(m)) {
            continue;
        }
        out.fields.push((*field).to_string());
        out.owners.insert(
            (*field).to_string(),
            owners.iter().map(|m| (*m).to_string()).collect(),
        );
        mods.extend(owners.iter().copied());
        if owners.len() == 1 {
            out.cleanable.push((*field).to_string());
        }
    }
    out.mods = mods.into_iter().map(str::to_string).collect();
    out
}
