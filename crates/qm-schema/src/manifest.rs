#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::version::{ParsedVersion, VersionReq};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

fn default_load_priority() -> i32 {
    50
}

/// Deserializes either `"authors": ["A", "B"]` or legacy `"author": "A"`.
#[derive(Deserialize)]
#[serde(untagged)]
enum AuthorsCompat {
    List(Vec<String>),
    Single(String),
}

fn deserialize_authors<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<AuthorsCompat>::deserialize(deserializer)?;
    Ok(match opt {
        Some(AuthorsCompat::List(v)) => v,
        Some(AuthorsCompat::Single(s)) => {
            if s.trim().is_empty() {
                Vec::new()
            } else {
                vec![s]
            }
        }
        None => Vec::new(),
    })
}

/// Deserializes legacy `"dependencies"` which could be `["gmenu", "gcore"]` or `{"gcore": ">=1.0.0"}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum LegacyDependencies {
    List(Vec<String>),
    Map(HashMap<String, String>),
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
/// Rich dependency and ordering relationships (Fabric / Factorio style).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModRelationships {
    /// Hard dependencies (`mod_id` -> version range like `">=1.0.0"` or `"*"`).
    #[serde(default)]
    pub requires: HashMap<String, String>,

    /// Soft dependencies recommended for best experience.
    #[serde(default)]
    pub recommends: HashMap<String, String>,

    /// Optional companion mods.
    #[serde(default)]
    pub suggests: HashMap<String, String>,

    /// Incompatible mods (`conflicts` or `breaks`).
    #[serde(default, alias = "breaks")]
    pub conflicts: HashMap<String, String>,

    /// Ordering constraint only (load after these mod IDs if they are enabled, without requiring them).
    #[serde(default, alias = "loadAfter")]
    pub load_after: Vec<String>,

    /// Ordering constraint only (load before these mod IDs if they are enabled).
    #[serde(default, alias = "loadBefore")]
    pub load_before: Vec<String>,

    /// Virtual capability IDs satisfied by this mod.
    #[serde(default)]
    pub provides: Vec<String>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
/// Parsed SMAPI-style update key (`GitHub:owner/repo#Asset.zip`, `Nexus:1234`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum ParsedUpdateKey {
    GitHub {
        owner: String,
        repo: String,
        asset: Option<String>,
    },
    Nexus {
        game_domain: String,
        mod_id: String,
    },
    Custom {
        raw: String,
    },
}

impl ParsedUpdateKey {
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed
            .strip_prefix("GitHub:")
            .or_else(|| trimmed.strip_prefix("github:"))
        {
            let (repo_part, asset) = match rest.split_once('#') {
                Some((r, a)) => (
                    r.trim(),
                    Some(a.trim().to_string()).filter(|s| !s.is_empty()),
                ),
                None => (rest.trim(), None),
            };
            if let Some((owner, repo)) = repo_part.split_once('/') {
                return ParsedUpdateKey::GitHub {
                    owner: owner.trim().to_string(),
                    repo: repo.trim().to_string(),
                    asset,
                };
            }
        } else if let Some(rest) = trimmed
            .strip_prefix("Nexus:")
            .or_else(|| trimmed.strip_prefix("nexus:"))
        {
            let parts: Vec<&str> = rest.split(':').collect();
            match parts.as_slice() {
                [domain, id] => {
                    return ParsedUpdateKey::Nexus {
                        game_domain: domain.trim().to_string(),
                        mod_id: id.trim().to_string(),
                    };
                }
                [id] if !id.trim().is_empty() => {
                    return ParsedUpdateKey::Nexus {
                        game_domain: "mudandblood".to_string(),
                        mod_id: id.trim().to_string(),
                    };
                }
                _ => {}
            }
        }
        ParsedUpdateKey::Custom {
            raw: trimmed.to_string(),
        }
    }
}

/// `save_content` in mod.json: what the mod adds that a save can hold (Phase E D87).
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveContentDecl {
    /// The mod's weapon tag -> the game weapon a saved one becomes while the mod is off.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub weapons: BTreeMap<String, String>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
/// Standardized `mod.json` v1 manifest with full backwards-compatibility for existing mods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModManifest {
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema_url: Option<String>,

    #[serde(default = "default_schema_version")]
    pub schema_version: u32,

    pub id: String,
    pub name: String,
    pub version: String,

    #[serde(default, alias = "author", deserialize_with = "deserialize_authors")]
    pub authors: Vec<String>,

    #[serde(default)]
    pub description: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,

    #[serde(default)]
    pub tags: Vec<String>,

    /// Ascending load priority: lower numbers load FIRST (e.g., GCore=5, GMenu=10, Gameplay=50).
    #[serde(default = "default_load_priority", alias = "priority")]
    pub load_priority: i32,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_version: Option<String>,

    /// Not used: the game loads `qm.toml` (or `quartermaster.toml`) and `qm/*.toml`. Kept so
    /// `validate` can warn about a mod that names another file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_patch: Option<String>,

    /// Where the launcher looks for updates: `GitHub:owner/repo#Asset.zip` (a GitHub release).
    /// Other keys are kept but not checked.
    #[serde(default, alias = "updateKeys")]
    pub update_keys: Vec<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus: Option<String>,

    #[serde(default)]
    pub relationships: ModRelationships,

    /// The oldest QuarterMaster this mod runs on: a version (that version or newer) or a range
    /// such as `">=1.2 <2"`. A QuarterMaster that does not meet it skips the mod (D61).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_qm: Option<String>,

    /// QuarterMaster features this mod needs (`qm_core::QM_FEATURES`). A QuarterMaster without
    /// one of them skips the mod (D61).
    // `default` last: specta reads the serde list in order and takes it as optional.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub qm_features: Vec<String>,

    /// Launcher check findings this mod's author checked and silences, as
    /// `"<check>:<name>"` or `"<check>:*"`, e.g. `"redefined_global:loadModSettings"` (D69).
    /// Not the qm.toml `[[overrides]]` entries.
    // `default` last: specta reads the serde list in order and takes it as optional.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub overrides: Vec<String>,

    /// Save content this mod adds to the game, so a save still loads when the mod is off
    /// (Phase E D87).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub save_content: Option<SaveContentDecl>,

    /// Legacy top-level `dependencies` field; merged into `relationships.requires` upon normalization.
    #[serde(default, skip_serializing)]
    dependencies: Option<LegacyDependencies>,
}

impl ModManifest {
    pub fn new(id: String, name: String, version: String) -> Self {
        Self {
            schema_url: Some("../../Quartermaster/schemas/mod.schema.json".to_string()),
            schema_version: CURRENT_SCHEMA_VERSION,
            id,
            name,
            version,
            authors: Vec::new(),
            description: String::new(),
            category: Some("Gameplay".to_string()),
            tags: Vec::new(),
            load_priority: default_load_priority(),
            game_version: Some(">=1.0".to_string()),
            entry_patch: None,
            update_keys: Vec::new(),
            homepage: None,
            github: None,
            nexus: None,
            relationships: ModRelationships::default(),
            min_qm: None,
            qm_features: Vec::new(),
            overrides: Vec::new(),
            save_content: None,
            dependencies: None,
        }
    }

    /// Parse a `mod.json` string and normalize legacy fields into the v1 structure.
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let mut manifest: ModManifest =
            serde_json::from_str(raw).map_err(|e| format!("Invalid mod.json: {e}"))?;
        manifest.normalize();
        Ok(manifest)
    }

    /// Load and normalize `mod.json` from disk.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&raw)
    }

    /// Consolidates legacy `dependencies`, `github`, and `nexus` fields into `relationships` and `update_keys`.
    pub fn normalize(&mut self) {
        if let Some(legacy_deps) = self.dependencies.take() {
            match legacy_deps {
                LegacyDependencies::List(list) => {
                    for dep_id in list {
                        self.relationships
                            .requires
                            .entry(dep_id.clone())
                            .or_insert_with(|| "*".to_string());
                        if !self.relationships.load_after.contains(&dep_id) {
                            self.relationships.load_after.push(dep_id);
                        }
                    }
                }
                LegacyDependencies::Map(map) => {
                    for (dep_id, req) in map {
                        self.relationships
                            .requires
                            .entry(dep_id.clone())
                            .or_insert(req);
                        if !self.relationships.load_after.contains(&dep_id) {
                            self.relationships.load_after.push(dep_id);
                        }
                    }
                }
            }
        }

        // Ensure all required dependencies are also in load_after by default
        let req_keys: Vec<String> = self.relationships.requires.keys().cloned().collect();
        for dep_id in req_keys {
            if !self.relationships.load_after.contains(&dep_id) {
                self.relationships.load_after.push(dep_id);
            }
        }

        // Convert legacy github URL/repo into update_keys if update_keys is empty
        if let Some(ref gh) = self.github {
            let key = if let Some(rest) = gh.strip_prefix("https://github.com/") {
                let repo_clean = rest.trim_end_matches('/');
                format!("GitHub:{repo_clean}")
            } else if gh.contains('/') && !gh.starts_with("http") {
                format!("GitHub:{gh}")
            } else {
                String::new()
            };
            if !key.is_empty() && !self.update_keys.contains(&key) {
                self.update_keys.push(key);
            }
        }
    }

    pub fn parsed_update_keys(&self) -> Vec<ParsedUpdateKey> {
        self.update_keys
            .iter()
            .map(|k| ParsedUpdateKey::parse(k))
            .collect()
    }

    /// Validate manifest fields and return a list of lint warnings/errors.
    pub fn validate(&self) -> Vec<ManifestDiagnostic> {
        let mut diags = Vec::new();

        if self.id.trim().is_empty() {
            diags.push(ManifestDiagnostic::error("Mod `id` cannot be empty."));
        } else if let Some(problem) = unlisted_mod_id(&self.id) {
            // Installed mods with such ids still load; only publishing refuses them.
            diags.push(ManifestDiagnostic::warning(problem));
        }

        if self.name.trim().is_empty() {
            diags.push(ManifestDiagnostic::error("Mod `name` cannot be empty."));
        }

        if let Some(category) = &self.category {
            if !MOD_CATEGORIES.contains(&category.as_str()) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "Mod `category` '{category}' is not one of: {}.",
                    MOD_CATEGORIES.join(", ")
                )));
            }
        }

        if let Err(e) = ParsedVersion::parse(&self.version) {
            diags.push(ManifestDiagnostic::warning(format!(
                "Mod `version` '{}' is malformed: {e}",
                self.version
            )));
        }

        if let Some(ref gv) = self.game_version {
            if let Err(e) = VersionReq::parse(gv) {
                diags.push(ManifestDiagnostic::error(format!(
                    "Invalid `game_version` requirement '{}': {e}",
                    gv
                )));
            }
        }

        for (dep_id, range) in &self.relationships.requires {
            if let Err(e) = VersionReq::parse(range) {
                diags.push(ManifestDiagnostic::error(format!(
                    "Invalid version range '{}' for required dependency '{}': {e}",
                    range, dep_id
                )));
            }
        }

        if let Some(ref min_qm) = self.min_qm {
            let t = min_qm.trim();
            if t.is_empty() || (ParsedVersion::parse(t).is_err() && VersionReq::parse(t).is_err()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "Invalid `min_qm` '{}': use a version such as '1.2.0' or a range such as '>=1.2 <2'.",
                    min_qm
                )));
            }
        }

        for (dep_id, range) in &self.relationships.conflicts {
            if let Err(e) = VersionReq::parse(range) {
                diags.push(ManifestDiagnostic::error(format!(
                    "Invalid version range '{}' for conflicting mod '{}': {e}",
                    range, dep_id
                )));
            }
        }

        if let Some(file) = self.entry_patch.as_deref().map(str::trim) {
            if !file.eq_ignore_ascii_case("qm.toml")
                && !file.eq_ignore_ascii_case("quartermaster.toml")
            {
                diags.push(ManifestDiagnostic::warning(format!(
                    "`entry_patch` is not used: the game loads qm.toml and the .toml files in qm/, so '{file}' is never loaded. Rename it to qm.toml or move it into qm/."
                )));
            }
        }

        for key in &self.update_keys {
            if !matches!(ParsedUpdateKey::parse(key), ParsedUpdateKey::GitHub { .. }) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "Update key '{key}' is not checked: the launcher looks for updates in GitHub releases (\"GitHub:owner/repo#ExampleMod.zip\") and the site's mod list."
                )));
            }
        }

        diags
    }
}

/// The mod categories `mod.json` may name (the editor schema lists the same).
pub const MOD_CATEGORIES: &[&str] = &[
    "Core", "UI", "Gameplay", "Content", "Audio", "Visuals", "Tools", "Dev", "Modpack", "Other",
];

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestDiagnostic {
    pub severity: DiagnosticSeverity,
    pub message: String,
}

impl ManifestDiagnostic {
    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            severity: DiagnosticSeverity::Error,
            message: msg.into(),
        }
    }

    pub fn warning(msg: impl Into<String>) -> Self {
        Self {
            severity: DiagnosticSeverity::Warning,
            message: msg.into(),
        }
    }

    pub fn info(msg: impl Into<String>) -> Self {
        Self {
            severity: DiagnosticSeverity::Info,
            message: msg.into(),
        }
    }
}

/// Multi-mod release index (`qm-release-index.json`) attached to GitHub Releases.
/// Allows a single GitHub API call to check accurate per-mod versions and SHA-256 digests
/// even in monorepos like `MnB-Mods`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseIndex {
    pub schema_version: u32,
    pub generated_at: String,
    pub repository: String,
    pub release_tag: String,
    pub mods: HashMap<String, ReleaseModEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseModEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub asset_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelog: Option<String>,
}

/// Generates the official JSON Schema for `mod.json` v1.
/// Whether the site's mod list takes `id`: 1 to 64 lowercase letters, digits, `_` or `-`
/// (the id becomes a folder of the site and a key of the mod index).
pub fn plain_mod_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Why the site's mod list would not list a mod with `id`, or None when it would.
pub fn unlisted_mod_id(id: &str) -> Option<String> {
    (!plain_mod_id(id)).then(|| {
        format!(
            "Mod `id` '{}' cannot be listed on the site's mod list: use 1 to 64 lowercase letters, digits, '_' or '-' (such as 'example_mod').",
            id.escape_default()
        )
    })
}

pub fn generate_mod_json_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "QuarterMaster Mod Manifest (mod.json v1)",
        "description": "Metadata, dependency relationships, load priority, and update keys for a QuarterMaster mod.",
        "type": "object",
        "required": ["id", "name", "version"],
        "properties": {
            "$schema": { "type": "string" },
            "schema_version": {
                "type": "integer",
                "default": 1,
                "description": "Schema version (currently 1)."
            },
            "id": {
                "type": "string",
                "pattern": "^[a-z0-9_-]+$",
                "maxLength": 64,
                "description": "Unique lowercase identifier for the mod (e.g. 'example_mod'): 1 to 64 lowercase letters, digits, '_' or '-'. The site's mod list takes no other id."
            },
            "name": {
                "type": "string",
                "description": "Human-readable display name of the mod."
            },
            "version": {
                "type": "string",
                "description": "Semantic version of the mod (e.g. '1.0.0')."
            },
            "authors": {
                "type": "array",
                "items": { "type": "string" },
                "description": "List of mod authors."
            },
            "description": {
                "type": "string",
                "description": "Summary description of the mod's features."
            },
            "category": {
                "type": "string",
                "enum": MOD_CATEGORIES,
                "description": "Primary organizational category."
            },
            "tags": {
                "type": "array",
                "items": { "type": "string" }
            },
            "load_priority": {
                "type": "integer",
                "default": 50,
                "description": "Ascending load priority: lower numbers execute FIRST (e.g. 5 = Core Framework, 50 = Gameplay, 90 = Dev/Tools)."
            },
            "game_version": {
                "type": "string",
                "description": "Supported Mud and Blood version range (e.g. '>=1.0')."
            },
            "entry_patch": {
                "type": "string",
                "deprecated": true,
                "description": "Not used. The game loads qm.toml (or quartermaster.toml) and every .toml file in qm/."
            },
            "update_keys": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Where the launcher looks for updates: 'GitHub:owner/repo#Asset.zip' (a GitHub release). Other keys are kept but not checked."
            },
            "homepage": { "type": "string" },
            "min_qm": {
                "type": "string",
                "description": "Oldest QuarterMaster this mod runs on: a version ('1.2.0' means that version or newer) or a range ('>=1.2 <2'). An older QuarterMaster skips the mod."
            },
            "qm_features": {
                "type": "array",
                "items": { "type": "string" },
                "description": "QuarterMaster features this mod needs, e.g. 'overrides' or 'anchors'. A QuarterMaster without one of them skips the mod."
            },
            "save_content": {
                "type": "object",
                "description": "What this mod adds that a save can hold, so the save still loads when the mod is off. See the modding wiki's What a mod is page: https://gamiseus.github.io/wiki/what-a-mod-is/",
                "properties": {
                    "weapons": {
                        "type": "object",
                        "additionalProperties": { "type": "string" },
                        "description": "The mod's weapon tag -> the game weapon (its tag, e.g. 'k98') a saved one becomes while the mod is off."
                    }
                }
            },
            "overrides": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Launcher check findings the author checked and silences, as '<check>:<name>' or '<check>:*', e.g. 'redefined_global:loadModSettings'. Not the qm.toml overrides. See the modding wiki's Working with other mods page: https://gamiseus.github.io/wiki/working-with-other-mods/"
            },
            "relationships": {
                "type": "object",
                "properties": {
                    "requires": {
                        "type": "object",
                        "additionalProperties": { "type": "string" },
                        "description": "Hard dependencies mapped to version ranges (e.g. {'other_mod': '>=1.0.0'})."
                    },
                    "recommends": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    },
                    "suggests": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    },
                    "conflicts": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    },
                    "load_after": {
                        "type": "array",
                        "items": { "type": "string" }
                    },
                    "load_before": {
                        "type": "array",
                        "items": { "type": "string" }
                    },
                    "provides": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                }
            }
        }
    })
}

/// Generates the official JSON Schema for `qm.toml` patch files.
pub fn generate_qm_toml_schema() -> serde_json::Value {
    let mut schema = qm_toml_schema_long_form();
    move_shared_keys_into_patch_tables(&mut schema);
    add_short_patch_lists(&mut schema);
    add_ordnance_tables(&mut schema);
    add_map_group(&mut schema);
    map_type_sprites(&mut schema);
    schema
}

/// A map type's sprites: a game image's name to a file in the mod, or to an entry as `[sprites]`
/// takes one.
fn map_type_sprites(schema: &mut serde_json::Value) {
    let Some(entry) = schema
        .pointer("/properties/sprites/additionalProperties")
        .cloned()
    else {
        return;
    };
    if let Some(s) = schema
        .pointer_mut("/properties/map_types/additionalProperties/properties/sprites")
        .and_then(|s| s.as_object_mut())
    {
        s.insert(
            "additionalProperties".into(),
            serde_json::json!({ "oneOf": [{ "type": "string", "description": "A file in the mod." }, entry] }),
        );
    }
}

/// `[map_types.<id>.groups.<name>]`, a definition of its own: a group's children are groups.
fn add_map_group(schema: &mut serde_json::Value) {
    let span = |what: &str| {
        serde_json::json!({ "oneOf": [
            { "type": "number", "exclusiveMinimum": 0 },
            { "type": "object", "additionalProperties": false, "properties": {
                "average": { "type": "number", "exclusiveMinimum": 0, "description": "Where most fall." },
                "min": { "type": "number", "exclusiveMinimum": 0, "description": "The least (0.8 times the average unless set)." },
                "max": { "type": "number", "exclusiveMinimum": 0, "description": "The most (1.4 times the average unless set)." } } }
        ], "description": what })
    };
    let weight = |what: &str| serde_json::json!({ "type": "number", "minimum": -10, "maximum": 10, "description": what });
    let min_max = |what: &str, min: &str, max: &str| {
        serde_json::json!({ "type": "object", "additionalProperties": false, "description": what, "properties": {
            "min": { "type": "number", "minimum": 0, "description": min }, "max": { "type": "number", "minimum": 0, "description": max } } })
    };
    let group = serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "description": "A group of objects, trees, rocks or decals put down by rules after the map type's own keys, on random numbers of its own. Needs \"map_groups\" in qm_features.",
        "properties": {
            "members": { "type": "array", "description": "What the group puts down, one picked by weight for each place.", "items": {
                "type": "object", "additionalProperties": false, "properties": {
                    "id": { "type": "string", "description": "Its name for rules, parents and buffs (\"<mod id>:<id>\" in held_by objects); its place in the list unless set." },
                    "object": { "type": "string", "description": "One of the game's map objects." },
                    "tree": { "type": "integer", "minimum": 1, "maximum": 10, "description": "One of the game's trees." },
                    "rock": { "type": "integer", "minimum": 1, "maximum": 5, "description": "One of the game's rocks." },
                    "image": { "type": "string", "description": "A file in the mod, or a game image's name." },
                    "as": { "enum": ["object", "tree", "decal", "ground"], "description": "What an image is: a standing object (the default), a tree (over the soldiers, blocking sight), a decal (flat on the ground) or ground (among the ground patches, under the roads)." },
                    "tile": { "type": "object", "additionalProperties": false, "description": "A ground picture repeated over this size, made as the mod loads.", "properties": {
                        "width": { "type": "number", "exclusiveMinimum": 0, "description": "How wide, in pixels." }, "height": { "type": "number", "exclusiveMinimum": 0, "description": "How high, in pixels." } } },
                    "blend": { "oneOf": [{ "type": "number", "minimum": 0 }, { "const": "round" }], "description": "A ground picture's edges faded over this many pixels, or round: faded from 70% of the way out to an oval's edge." },
                    "weight": { "type": "number", "minimum": 0, "description": "How often it is picked (1)." },
                    "cover": { "description": "Its cover, as a place entry's." },
                    "destroyed": { "type": "string", "description": "The image it leaves when destroyed." },
                    "rotation": { "type": "number", "description": "Degrees, over the group's rotation." },
                    "size": { "type": "number", "exclusiveMinimum": 0, "description": "Its size as the game's (10: the image's own), over the group's scale." },
                    "side": { "enum": ["allied", "axis"], "description": "Whose it is, for buffs held by it." },
                    "radius": { "type": "number", "exclusiveMinimum": 0, "description": "A tree's reach for sight (the game's for its type, or 40% of an image's width)." },
                    "where": { "type": "object", "description": "Only where this holds (modes, steps, sectors ...)." },
                    "parents": { "type": "array", "items": { "type": "string" }, "description": "A child group's member: only round parents of these member ids." },
                    "buffs": { "type": "array", "items": { "type": "string" }, "description": "Buffs held by this member's pieces only." },
                    "state": { "$ref": "#/definitions/map_state" },
                    "layer": { "enum": ["ground", "flat", "standing", "over"], "description": "Where it draws: ground (the ground patches, under the roads), flat (a decal), standing (an object), over (over the soldiers, hiding no one and casting no shadow). Its kind's unless given." },
                    "looks": { "type": "array", "description": "Other looks: one picked by weight as each piece goes down, among those whose where, snow and factions hold; none holding, its own.", "items": {
                        "type": "object", "additionalProperties": false, "required": ["image"], "properties": {
                            "image": { "type": "string" }, "destroyed": { "type": "string" },
                            "where": { "type": "object" },
                            "snow": { "type": "boolean", "description": "Only on a battle with snow (true) or without (false)." },
                            "factions": { "type": "array", "items": { "type": "string" }, "description": "Only when either side is one of these factions (a faction replacement's id)." },
                            "weight": { "type": "number", "minimum": 0, "maximum": 1000 } } } },
                    "on_destroyed": { "type": "object", "additionalProperties": false, "description": "What it sets off when destroyed in battle, after the game's own destruction; blasts setting off blasts stop five deep.", "properties": {
                        "explosion": { "type": "string", "description": "An explosion's tag at its spot: the game's, or one in [[explosions]]." },
                        "fire": { "type": "number", "exclusiveMinimum": 0, "description": "A fire of the game's of this size at its spot (the game's createFire size; 4 is a small one)." },
                        "spawn": { "type": "string", "description": "A group of this map type: its members put round the spot (per_parent of them, within parent_distance)." },
                        "buff": { "type": "string", "description": "A buff held by what it left (its wreck)." } } },
                    "zone": { "$ref": "#/definitions/map_zone" },
                    "spawns": { "$ref": "#/definitions/map_spawns" },
                    "garrison": { "$ref": "#/definitions/map_garrison" },
                    "objective": { "$ref": "#/definitions/map_objective" },
                    "light": { "type": "object", "additionalProperties": false, "required": ["size"], "description": "Light at night, as a fire of this size near the screen gives (the game's createFire size); no flames, harm or spreading.", "properties": {
                        "size": { "type": "number", "exclusiveMinimum": 0, "description": "The size of the fire whose light it gives (the game's createFire size; 4 is a small one)." } } },
                    "prefab": { "type": "array", "description": "Pieces put down together at their offsets from the spot, turned as one: all fit, or none goes down.", "items": {
                        "type": "object", "additionalProperties": false, "properties": {
                            "object": { "type": "string" }, "tree": { "type": "integer", "minimum": 1, "maximum": 10 },
                            "rock": { "type": "integer", "minimum": 1, "maximum": 5 }, "image": { "type": "string" },
                            "as": { "enum": ["object", "tree", "decal"] },
                            "dx": { "type": "number", "description": "Across from the spot, before the turn." },
                            "dy": { "type": "number", "description": "Down from the spot, before the turn." },
                            "rotation": { "type": "number", "description": "Degrees, over the prefab's turn." },
                            "size": { "type": "number", "exclusiveMinimum": 0 }, "cover": {}, "destroyed": { "type": "string" },
                            "side": { "enum": ["allied", "axis"] } } } }
                } } },
            "count": { "type": "integer", "minimum": 0, "description": "How many pieces the group puts down. With neither count nor density, as many as fit in its area at its spacing. 0 puts none down by its rules: a group only hand placements fill." },
            "density": { "type": "number", "minimum": 0, "description": "How many pieces for each 1000 pixels of the map's length, so a longer map gets more. count wins when both are set." },
            "area": { "type": "object", "additionalProperties": false, "description": "A box the pieces stay inside, given by where its four sides are, in game pixels. from and to are its left and right sides, counted along the map from the squad's start (0) to the far end. top and bottom are its top and bottom sides, counted down from the top edge (0) to the bottom edge (720). A side left unset is the map's own edge: { top = 0, bottom = 100 } is the strip along the top edge, { top = 620 } the strip along the bottom. The first 600 pixels stay clear anyway (keep_start_clear).", "properties": {
                "from": { "type": "number", "description": "Where its left side is, in pixels along the map from the squad's start (0)." },
                "to": { "type": "number", "description": "Where its right side is, in pixels along the map from the squad's start (the far end unless set)." },
                "top": { "type": "number", "description": "Where its top side is, in pixels down from the top edge (0)." },
                "bottom": { "type": "number", "description": "Where its bottom side is, in pixels down from the top edge (720, the bottom edge, unless set); more than top." } } },
            "spacing": span("How far apart its pieces keep, in pixels: no two nearer than min. One number n means a min of 0.8 n. With neither count nor density, the pieces fill the area about this far apart. Unset: 40 to 120."),
            "scale": span("How big each piece is, 1 being its usual size. One number sizes them all alike; { average, min, max } picks each piece's size between min and max, most near the average."),
            "rotation": { "oneOf": [{ "type": "number" }, { "const": "random" }, { "type": "object", "additionalProperties": false, "required": ["face"], "properties": { "face": { "type": "string", "description": "The group whose nearest piece it turns toward." } } }], "description": "How each piece is turned: random (the default), a number of degrees for all of them, or { face = \"<group>\" } to turn toward that group's nearest piece. Unset, a building keeps the turn the game's builder gives it with its floors." },
            "rotation_jitter": { "type": "number", "minimum": 0, "description": "Up to this many degrees either way added at random to each piece's turn." },
            "edge_distance": min_max("Hard limits on how far a piece is from the nearer of the top and bottom edges, in pixels: { min = 100 } keeps a strip 100 pixels deep clear along both edges, { max = 100 } keeps pieces in those strips.", "At least this far from both edges (0).", "At most this far from the nearer edge."),
            "end_distance": min_max("Hard limits on how far a piece is from the nearer of the map's start and far end, in pixels: { min = 2000 } keeps the first and last 2000 pixels clear.", "At least this far from both ends (0).", "At most this far from the nearer end."),
            "edge_weight": weight("-10 to 10. Above 0, pieces gather toward the top and bottom edges: at 10, ten times as likely at an edge as in the middle. Below 0 they keep off the edges: at -10, none right at them. 0 or unset changes nothing."),
            "centre_weight": weight("-10 to 10. Above 0, pieces gather toward the middle of the map's height (at 10, ten times as likely there as at the edges); below 0 they keep off it (at -10, none in the very middle)."),
            "start_weight": weight("-10 to 10. Above 0, pieces gather toward the squad's start (at 10, ten times as likely there), fading to no effect halfway along; below 0 they keep off it."),
            "end_weight": weight("-10 to 10. Above 0, pieces gather toward the far end (at 10, ten times as likely there), fading to no effect halfway along; below 0 they keep off it."),
            "middle_weight": weight("-10 to 10. Above 0, pieces gather toward the middle of the map's length (at 10, ten times as likely there), fading to no effect at both ends; below 0 they keep off it."),
            "falloff": { "enum": ["smooth", "linear"], "description": "How the weights fade between where they are full and where they stop: smooth (eased at both ends, the default) or linear." },
            "keep_start_clear": { "type": "number", "minimum": 0, "description": "Nothing nearer the map's start than this, in pixels, so the squad starts on open ground (600). Children, spans along the map, lines round a group and fixed pieces don't keep to it." },
            "near": { "type": "array", "description": "Toward (weight above 0) or away from (below 0) another group of the map type, or roads, buildings, objects, trees or rocks: full within range, fading to none at twice it. 10 and -10 are hard rules.", "items": {
                "type": "object", "additionalProperties": false, "required": ["group"], "properties": {
                    "group": { "type": "string", "description": "A group of this map type that goes down before this one, or roads, buildings, objects, trees or rocks." },
                    "weight": { "type": "number", "minimum": -10, "maximum": 10, "description": "Above 0, toward it: at 10 every piece within range. Below 0, away: at -10 none within range (0)." },
                    "range": { "type": "number", "exclusiveMinimum": 0, "description": "Within this many pixels the rule is full; it fades to nothing at twice this (150)." } } } },
            "noise": { "type": "object", "additionalProperties": false, "description": "Patches: smooth random noise over the map, its own for each seed, and pieces gather where it is high. Set any of its keys to use it.", "properties": {
                "size": { "type": "number", "exclusiveMinimum": 0, "description": "How wide a patch is, in pixels (400)." },
                "threshold": { "type": "number", "minimum": 0, "maximum": 1, "description": "0 to 1: where the noise is below this, no pieces at all (0). Higher leaves fewer, smaller patches." },
                "weight": { "type": "number", "minimum": -10, "maximum": 10, "description": "-10 to 10: how much likelier pieces are where the noise is highest (10)." } } },
            "clumps": { "type": "object", "additionalProperties": false, "description": "Clumps: count centres put at random in the area, every piece within radius of one, thicker toward its middle (a tenth as likely at its edge). Clumps hold only so many: a larger count or density leaves the rest finding no room. Set count or radius to use it.", "properties": {
                "count": { "type": "integer", "minimum": 1, "description": "How many clumps (3)." },
                "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How far a clump reaches from its middle, in pixels (200)." } } },
            "overlap": { "oneOf": [{ "type": "boolean" }, { "type": "array", "items": { "enum": crate::faction::maps::MAP_OVERLAP_KINDS } }], "description": "What its pieces may stand on: true for anything, or a list of kinds (road, building, object, tree, rock, water). Unset or false, they keep clear of all of those; a decal or an over piece keeps off buildings only, a ground patch off nothing." },
            "pad": { "type": "number", "minimum": 0, "description": "Room in pixels kept between a piece and what it may not stand on (6)." },
            "priority": { "type": "number", "description": "Groups with a higher number go down first (50; a line across or along the map 90, shelling 10). A group named by another's near-rule, along, line, span_start or span_end goes down before it." },
            "where": { "type": "object", "description": "Only where this holds (modes, steps, sectors ...)." },
            "buffs": { "type": "array", "items": { "type": "string" }, "description": "Buffs held by everything the group puts down." },
            "per_parent": { "oneOf": [{ "type": "integer", "minimum": 0 }, { "type": "object", "additionalProperties": false, "properties": { "min": { "type": "integer", "minimum": 0, "description": "The fewest round a parent (1)." }, "max": { "type": "integer", "minimum": 0, "description": "The most round a parent (1)." } } }], "description": "A child group: how many go round each piece of its parent group. One number, or { min, max } for a count picked between them (1)." },
            "parent_distance": min_max("A child group: how far from the middle of its parent piece, in pixels (0 to 80).", "At least this far (0).", "At most this far (80)."),
            "on_parent": { "type": "boolean", "description": "A child group: right on its parent's spot, not round it." },
            "children": { "type": "object", "description": "Groups put down round this group's members.", "additionalProperties": { "$ref": "#/definitions/map_group" } },
            "mark": { "type": "object", "additionalProperties": false, "description": "Each member leaves an area of this kind (its box, or a circle of radius), listed for Lua (QM.Maps.areas); effects are buffs held by the soldiers inside one. With obstacle, the game's steering takes soldiers round it (QM.Obstacles); otherwise QuarterMaster moves no one round them.", "properties": {
                "kind": { "type": "string", "description": "impassable (the default), water, or a name of your own." },
                "radius": { "type": "number", "exclusiveMinimum": 0, "description": "A circle of this radius round each piece, in place of its box." },
                "effects": { "type": "array", "items": { "type": "string" }, "description": "Buffs held while inside." },
                "obstacle": { "type": "boolean", "description": "true: each area also goes on QM.Obstacles, so the game's steering takes soldiers round it as it does round a fire. Needs obstacles in qm_features." },
                "margin": { "type": "number", "minimum": 0, "description": "With obstacle: how far round the area soldiers keep clear, in pixels (0)." } } },
            "span": { "enum": ["across", "along"], "description": "Lines from edge to edge: across the map (top to bottom) or along it (start to far end). count says how many lines (1); the group's rules pick where, at least spacing apart (a number, or its min; 300 unless set). Spans go down before other groups (priority 90 unless set)." },
            "span_by": { "enum": ["repeat", "scale"], "description": "Pieces end to end (repeat, the default), or one piece stretched to the whole line." },
            "span_from": { "enum": ["top", "bottom", "start", "end", "centre"], "description": "Which end the pieces start from; the overlapping one goes at the other end (or both, from the centre)." },
            "span_bounds": { "enum": ["inside", "overflow"], "description": "Kept on the map (inside, the default) or whole pieces past the edges." },
            "span_fit": { "enum": ["edges", "scale"], "description": "Inside: the end piece whole, moved back over its neighbour to end at the edge (edges, the default), or every piece scaled to fit." },
            "pieces": { "type": "object", "additionalProperties": false, "description": "Member ids for the first piece, the ones between and the last.", "properties": {
                "start": { "type": "string", "description": "The member id of the line's first piece." },
                "middle": { "type": "string", "description": "The member id of the pieces between." },
                "ending": { "type": "string", "description": "The member id of the line's last piece." },
                "bend": { "type": "string", "description": "Laid over each bend of 4 degrees or more." } } },
            "state": { "$ref": "#/definitions/map_state" },
            "hill": { "type": "object", "additionalProperties": false, "description": "Hills: round each piece (a patch of the game's ground unless members are given), a marked area \"hill\" whose soldiers hold high ground (a buff like the game's highGround: 10 damage resistance, detection and damage), and slopes either side across the map that slow those walking up them.", "properties": {
                "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How far it reaches (200)." },
                "crest": { "type": "number", "minimum": 0, "description": "How far from the middle the slopes start (a third of the radius)." },
                "buff": { "type": "string", "description": "The buff held on it, in place of high ground." },
                "ridge": { "type": "boolean", "description": "Its crest blocks sight across it, unless whoever looks or is looked at stands on the hill." } } },
            "shelling": { "type": "object", "additionalProperties": false, "description": "Old shelling: the group's members are shell holes (the game's crater unless given), put down after the other groups; round each, objects and trees destroyed by chance as a blast leaves them, the ground scorched by chance.", "properties": {
                "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How far round each hole (80)." },
                "destroyed": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that each object or tree within reach is destroyed (50)." },
                "scorch": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 of a burnt patch at each hole (30)." } } },
            "river": { "type": "boolean", "description": "A span that is a river: the game's river piece unless members are given, water along it (slows), the old keys' trees and rocks beside it cleared, a bridge or a ford where a road crosses." },
            "bridge": { "type": "string", "description": "A river span's member put where a road crosses it, its deck along the road (unturned it runs down); the water under the road becomes a wooden floor." },
            "ford_chance": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that a road crossing this river is a ford: no bridge, the water stays." },
            "curve": { "type": "number", "minimum": 0, "maximum": 10, "description": "How much the line wanders: 0 (straight, the default) to 10." },
            "span_start": { "oneOf": [{ "type": "number", "minimum": 0 }, { "type": "string" }], "description": "Where the line starts: a distance along its run, or a span group it starts at." },
            "span_end": { "oneOf": [{ "type": "number", "minimum": 0 }, { "type": "string" }], "description": "Where the line ends: a distance along its run, or a span group it ends at (a T where it meets it)." },
            "junction_spacing": { "type": "number", "minimum": 0, "description": "Crossings closer than this along the road are one junction (200)." },
            "junction_clear": { "type": "number", "minimum": 0, "description": "A square this wide kept clear round each junction." },
            "road": { "oneOf": [{ "type": "boolean" }, { "enum": crate::faction::maps::MAP_ROADS }], "description": "A span that is a road of the game's: drawn and cleared as its roads, kept off by buildings, driven along when along the map; true is dirt. With no members, the game's road image. A piece with an image of the mod's own needs as = \"decal\"." },
            "width": { "type": "number", "exclusiveMinimum": 0, "description": "A span's width, for what keeps off it (its image's width)." },
            "junction": { "oneOf": [{ "type": "string" }, { "type": "object", "additionalProperties": false, "properties": {
                "cross": { "type": "string", "description": "The member id where two roads cross." },
                "t": { "type": "string", "description": "The member id where one road ends at another; its stem points down unturned." },
                "l": { "type": "string", "description": "The member id where both roads end, at a corner; its arms point right and down unturned." } } }],
                "description": "A member id put where this road span meets another, or one for each shape: cross, t (one ends at the other; its stem points down unturned), l (both end; its arms point right and down unturned)." },
            "shape": { "$ref": "#/definitions/map_shape" },
            "pattern": { "type": "object", "additionalProperties": false, "required": ["kind"], "description": "Spots from a pattern in place of scattered ones, then the group's usual checks: grid, rows or staggered (every other row moved half a step). On a span, its lines at regular places, one every spacing across its area (a street every block), each moved by up to jitter; count caps them, else one at each place.", "properties": {
                "kind": { "enum": ["grid", "rows", "staggered"], "description": "grid or rows (spots in rows and columns), or staggered (every other row moved half a step)." },
                "spacing": { "oneOf": [{ "type": "number", "exclusiveMinimum": 0 }, { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }], "description": "Across and down between spots: a number, or [dx, dy]." },
                "jitter": { "type": "number", "minimum": 0, "description": "Each spot moved by up to this." },
                "angle": { "type": "number", "description": "The pattern turned, in degrees." } } },
            "mask": { "type": "string", "description": "A painted greyscale picture in the mod, stretched over the area: its brightness is the density (black: none)." },
            "by_parent": { "type": "object", "description": "A child group's rules for parents of one member, by that member's id: on_parent, parent_distance, per_parent, which of its members go there, and a pattern round the parent.", "additionalProperties": { "type": "object", "additionalProperties": false, "properties": {
                "on_parent": { "type": "boolean" }, "parent_distance": { "type": "object" }, "per_parent": {},
                "pattern": { "enum": ["ring", "cluster", "scatter", "line"], "description": "ring: evenly round pattern_radius; cluster: close in, within a third of it; scatter: anywhere within it; line: across it through the parent." },
                "pattern_radius": { "type": "number", "exclusiveMinimum": 0 }, "pattern_count": { "type": "integer", "minimum": 1 },
                "members": { "type": "array", "items": { "type": "string" }, "description": "The child's member ids that go with this parent." } } } },
            "line": { "type": "object", "additionalProperties": false, "description": "A line of pieces round each member of another group (a fence round a farmyard), or along a shape's edge (a hedge round a field): straight pieces end to end, corners, towers, gates where roads cross.", "properties": {
                "around": { "type": "string", "description": "The group whose members it goes round." },
                "shape": { "$ref": "#/definitions/map_shape" },
                "pad": { "type": "number", "minimum": 0, "description": "How far outside each member's box (30)." },
                "pieces": { "type": "object", "additionalProperties": false, "description": "Member ids: straight (the first member unless set), corner (unturned, its arms go right and down), tower, gate (where a road crosses; a gap without), ending (where it meets a line it joins).", "properties": {
                    "straight": { "type": "string" }, "corner": { "type": "string" }, "tower": { "type": "string" }, "gate": { "type": "string" }, "ending": { "type": "string" } } },
                "tower_every": { "type": "integer", "minimum": 1, "description": "A tower in place of every this many straight pieces." },
                "gap": { "type": "number", "minimum": 0, "description": "Extra room left where a road crosses." },
                "joins": { "type": "array", "items": { "type": "string" }, "description": "Line groups it joins: an end piece where it meets one." },
                "piece_length": { "type": "number", "exclusiveMinimum": 0, "description": "A piece's length along the line (its image's height)." } } },
            "along": { "type": "object", "additionalProperties": false, "required": ["group"], "description": "Members (buildings, or any object) (no trees, rocks, decals or prefabs) set along a span group's sides, turned with their doors toward it.", "properties": {
                "group": { "type": "string", "description": "The span group (a line across or along the map, such as a road) its members are set beside." },
                "side": { "enum": ["both", "left", "right"], "description": "Which side of the line: both (the default), left or right." },
                "fill": { "oneOf": [{ "enum": ["one", "fill"] }, { "type": "integer", "minimum": 1 }], "description": "Members one behind another away from the line: one (the default), fill (as many as fit, up to 10) or a number." },
                "align": { "enum": ["near", "centre", "far"], "description": "Between this line and the next one beside it: set against this one (near, the default), centred, or against the other (far)." },
                "no_room": { "oneOf": [{ "enum": ["shift", "smaller", "widen", "skip"] }, { "type": "array", "items": { "enum": ["shift", "smaller", "widen", "skip"] } }], "description": "Where a member doesn't fit: smaller and widen are tried there first (the smallest member; set right at the line's edge), then shift (along, the default) or skip (an empty lot)." },
                "shift_max": { "type": "number", "minimum": 0, "description": "How far shift moves along before leaving an empty lot." },
                "setback": { "type": "object", "additionalProperties": false, "description": "How far back from the line's edge each member stands, in pixels.", "properties": { "min": { "type": "number", "minimum": 0, "description": "At least this far back (20)." }, "max": { "type": "number", "minimum": 0, "description": "At most this far back (40)." } } },
                "gap": { "type": "number", "minimum": 0, "description": "Room in pixels kept between neighbouring members along the line (40)." } } }
        }
    });
    let mut group = group;
    if let Some(props) = group.get_mut("properties").and_then(|p| p.as_object_mut()) {
        props.insert("chance".into(), serde_json::json!({ "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that the group is on a map at all, rolled for each seed (100)." }));
        props.insert("vacant".into(), serde_json::json!({ "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that each of its places is left empty: a gap among its pieces, an empty lot along a street (0)." }));
        props.insert("rooftops".into(), rooftops_schema("A rooftop on the group's buildings that have a roof, as the map type's rooftops: an object there with the high ground's aura."));
        props.insert(
            "where".into(),
            where_schema(
                "Only where this holds: game modes, and in the Campaign steps and sectors.",
            ),
        );
        if let Some(member) = props
            .get_mut("members")
            .and_then(|m| m.pointer_mut("/items/properties"))
            .and_then(|m| m.as_object_mut())
        {
            member.insert(
                "where".into(),
                where_schema(
                    "Only where this holds: game modes, and in the Campaign steps and sectors.",
                ),
            );
            member.insert("cover".into(), cover_schema());
            if let Some(piece) = member
                .get_mut("prefab")
                .and_then(|m| m.pointer_mut("/items/properties"))
                .and_then(|m| m.as_object_mut())
            {
                piece.insert("cover".into(), cover_schema());
            }
        }
    }
    if let Some(defs) = schema
        .get_mut("definitions")
        .and_then(|d| d.as_object_mut())
    {
        defs.insert("map_group".into(), group);
        for (name, def) in crate::faction::ground::schema_defs(
            &objective_schema(),
            where_schema(
                "Only where this holds: game modes, and in the Campaign steps and sectors.",
            ),
        ) {
            defs.insert(name.into(), def);
        }
        defs.insert(
            "map_shape".into(),
            serde_json::json!({
                "type": "object", "additionalProperties": false, "required": ["kind"],
                "description": "A shape: rect { x0, y0, x1, y1 }, ellipse { x, y, rx, ry }, polygon { points = [[x, y], ...] }, blob { x, y, radius, roughness } (a circle with a ragged edge) or band { group, width } (within width / 2 of a span group's lines).",
                "properties": {
                    "kind": { "enum": ["rect", "ellipse", "polygon", "blob", "band"], "description": "Which shape: rect, ellipse, polygon, blob or band. The keys that go with it say which they are for." },
                    "x0": { "type": "number", "description": "rect: where its left side is, in pixels along the map from the squad's start." },
                    "y0": { "type": "number", "description": "rect: where its top side is, in pixels down from the top edge." },
                    "x1": { "type": "number", "description": "rect: where its right side is, in pixels along the map (more than x0)." },
                    "y1": { "type": "number", "description": "rect: where its bottom side is, in pixels down from the top edge (more than y0)." },
                    "x": { "type": "number", "description": "ellipse and blob: the middle, pixels along from the map's start." },
                    "y": { "type": "number", "description": "ellipse and blob: the middle, pixels down from the top edge." },
                    "rx": { "type": "number", "description": "ellipse: half its width." },
                    "ry": { "type": "number", "description": "ellipse: half its height (rx unless set)." },
                    "radius": { "type": "number", "description": "blob: how far its edge is from the middle (200)." },
                    "roughness": { "type": "number", "minimum": 0, "maximum": 1, "description": "blob: 0 (a circle) to 1 (most ragged) (0.3)." },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "description": "polygon: its corners in turn, [[x, y], ...]." },
                    "group": { "type": "string", "description": "band: the span group whose lines it follows." },
                    "width": { "type": "number", "exclusiveMinimum": 0, "description": "band: how wide, centred on the lines (200)." }
                }
            }),
        );
        defs.insert(
            "map_state".into(),
            serde_json::json!({
                "type": "object", "additionalProperties": false,
                "description": "Put down as a blast left it (objects, trees and buildings) or burnt (a burnt patch under it), by chances in 100. A member's replaces its group's whole.",
                "properties": {
                    "destroyed": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that a piece is put down destroyed." },
                    "burnt": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that a piece is put down burnt, on a burnt patch." },
                    "rubble": { "type": "object", "additionalProperties": false, "required": ["group"], "description": "A group put round each destroyed member, as children round a parent (per_parent, parent_distance; radius its farthest, 80, when parent_distance has no max). A member's own goes round its own pieces.", "properties": {
                        "group": { "type": "string", "description": "The group of this map type put round each destroyed piece." },
                        "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How far from the piece, in pixels (80)." } } }
                }
            }),
        );
    }
}

/// `[[ordnance]]`, `[[explosions]]` and `[[waves]]` take the faction file's entries: the
/// definitions come from `faction.schema.json`, so the two files never differ.
fn add_ordnance_tables(schema: &mut serde_json::Value) {
    let Ok(faction) =
        serde_json::from_str::<serde_json::Value>(crate::faction::FACTION_JSON_SCHEMA)
    else {
        return;
    };
    if let (Some(from), Some(to)) = (
        faction.get("definitions").and_then(|d| d.as_object()),
        schema
            .get_mut("definitions")
            .and_then(|d| d.as_object_mut()),
    ) {
        for (name, def) in from {
            to.entry(name.clone()).or_insert_with(|| def.clone());
        }
    }
    if let Some(props) = schema.get_mut("properties").and_then(|p| p.as_object_mut()) {
        props.insert("explosions".into(), serde_json::json!({
            "type": "array",
            "description": "Explosions on the game's own, with numbers changed, for any mod: \"<mod id>:<id>\" in Lua. An [[ordnance]] entry names one by its id. Needs \"ordnance_tables\" in qm_features. See the modding wiki's Ordnance page: https://gamiseus.github.io/wiki/ordnance/",
            "items": { "$ref": "#/definitions/explosion" }
        }));
        props.insert("ordnance".into(), serde_json::json!({
            "type": "array",
            "description": "Ordnance for any mod: grenades, rifle grenades, mortars, artillery, air strikes, supply drops, drones and aircraft that land, with their explosions, on a class skill or in place of the game's own (replaces, for both sides unless sides is set). Files are relative to the mod folder; \"<mod id>:<id>\" in Lua. A reskin of a game grenade is a faction's: in qm.toml, replace its images in assets/. Needs \"ordnance_tables\" in qm_features. See the modding wiki's Ordnance page: https://gamiseus.github.io/wiki/ordnance/",
            "items": { "$ref": "#/definitions/ordnance" }
        }));
        props.insert("waves".into(), serde_json::json!({
            "type": "array",
            "description": "The enemy's soldiers and vehicles, for any mod: by Classic wave (wave) and Campaign battle (where), each entry's units made as the game makes its own (SS, Fallschirmjager, Volkssturm and the rest) and its vehicles sent in as the game's, with the game's own or in place of its regular soldiers and vehicles (mode = \"replace\"). Needs \"wave_tables\" in qm_features. See the modding wiki's Campaign maps and waves page: https://gamiseus.github.io/wiki/campaign-maps-and-waves/",
            "items": { "$ref": "#/definitions/wave" }
        }));
        props.insert("spawn_zones".into(), serde_json::json!({
            "type": "array",
            "description": "Areas enemy groups come out of while a battle goes on, on any map, for any mod: what comes, how often, and the rules for when (none of the squad near, out of its sight, off screen). A map type's areas and pieces have their own (spawns). Needs \"spawn_zones\" in qm_features. See the modding wiki's Zones and spawns page: https://gamiseus.github.io/wiki/zones-and-spawns/",
            "items": { "$ref": "#/definitions/spawn_zone" }
        }));
        props.insert("civilians".into(), serde_json::json!({
            "type": "array",
            "description": "People of neither side on the battle map, for any mod: groups by count and Campaign battle (where), starting in and around the map's buildings, each drawn with one of its looks (a folder of frames). They wander, run from gunfire and blasts, and can be hit by stray shots and explosions; killing one can cost the shooter experience (penalty), and some can be enemy fighters in hiding (hidden). Files are relative to the mod folder. Needs \"civilians\" in qm_features. See the modding wiki's Civilians page: https://gamiseus.github.io/wiki/civilians/",
            "items": { "$ref": "#/definitions/civilians" }
        }));
    }
}

/// The keys every patch type shares (`priority`, `before`, `after`, `on_failure`) go in the
/// patch's own table, where the loader reads them. A `[[patches]]` entry holds exactly one
/// table (`[patches.pattern]` and so on); a key beside it stops the file from loading.
fn move_shared_keys_into_patch_tables(schema: &mut serde_json::Value) {
    let shared = [
        (
            "priority",
            serde_json::json!({ "type": "integer", "description": "Overrides the mod's priority for this patch. Lower runs first." }),
        ),
        (
            "before",
            serde_json::json!({ "type": "array", "items": { "type": "string" }, "description": "Patches this one runs before, by id, \"mod_id:patch_id\" or \"mod_id:*\"." }),
        ),
        (
            "after",
            serde_json::json!({ "type": "array", "items": { "type": "string" }, "description": "Patches this one runs after, by id, \"mod_id:patch_id\" or \"mod_id:*\"." }),
        ),
        (
            "on_failure",
            serde_json::json!({ "type": "string", "enum": ["warn", "skip_patch", "skip_mod", "abort"], "default": "warn" }),
        ),
        ("description", serde_json::json!({ "type": "string" })),
    ];
    for (kind, keys) in [
        (
            "pattern",
            &["priority", "before", "after", "on_failure", "description"][..],
        ),
        (
            "regex",
            &["priority", "before", "after", "on_failure", "description"][..],
        ),
        ("copy", &["priority", "before", "after", "on_failure"][..]),
        ("module", &["priority", "on_failure"][..]),
    ] {
        let Some(props) = schema
            .pointer_mut(&format!(
                "/properties/patches/items/properties/{kind}/properties"
            ))
            .and_then(|p| p.as_object_mut())
        else {
            continue;
        };
        for (key, value) in &shared {
            if keys.contains(key) && !props.contains_key(*key) {
                props.insert((*key).to_string(), value.clone());
            }
        }
    }
    if let Some(entry) = schema
        .pointer_mut("/properties/patches/items")
        .and_then(|e| e.as_object_mut())
    {
        if let Some(props) = entry.get_mut("properties").and_then(|p| p.as_object_mut()) {
            for key in ["id", "name", "priority", "before", "after", "on_failure"] {
                props.remove(key);
            }
        }
        entry.insert("minProperties".to_string(), serde_json::json!(1));
        entry.insert("maxProperties".to_string(), serde_json::json!(1));
        entry.insert(
            "description".to_string(),
            serde_json::json!("One patch: exactly one of [patches.pattern], [patches.regex], [patches.copy] or [patches.module], with all of the patch's keys inside it."),
        );
    }
}

/// Every patch type takes `group`, and each type is also a top-level list (`[[pattern]]`,
/// `[[regex]]`, `[[copy]]`, `[[module]]`) whose entries are that type's table.
fn add_short_patch_lists(schema: &mut serde_json::Value) {
    const TYPES: [&str; 4] = ["pattern", "regex", "copy", "module"];
    let group = serde_json::json!({
        "type": "string",
        "description": "A label the launcher lists this patch under, such as \"HUD\". The loader does not use it."
    });
    let mut lists = Vec::new();
    for name in TYPES {
        let Some(table) =
            schema.pointer_mut(&format!("/properties/patches/items/properties/{name}"))
        else {
            continue;
        };
        if let Some(props) = table.get_mut("properties").and_then(|p| p.as_object_mut()) {
            props.insert("group".to_string(), group.clone());
        }
        lists.push((name, table.clone()));
    }
    if let Some(props) = schema.get_mut("properties").and_then(|p| p.as_object_mut()) {
        for (name, table) in lists {
            props.insert(
                name.to_string(),
                serde_json::json!({
                    "type": "array",
                    "description": format!("{name} patches in the short form: each [[{name}]] entry is one patch, the same table as [patches.{name}] under [[patches]]. Both forms can be mixed in one file."),
                    "items": table
                }),
            );
        }
    }
}

/// A condition's bc_mods table: each of the game's battle-condition numbers by name, from the
/// catalogue the checks use, so the two never differ.
fn condition_bc_mods_schema() -> serde_json::Value {
    let mut props = serde_json::Map::new();
    for (name, _, flag, what) in crate::faction::vanilla::BC_MODS {
        let v = if *flag {
            serde_json::json!({ "enum": [0, 1], "description": format!("{what} 1 or 0.") })
        } else {
            serde_json::json!({ "type": "number", "description": what })
        };
        props.insert((*name).to_string(), v);
    }
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "description": "The game's battle-condition numbers, added to the game's while the condition holds (a flag is set to 1 or 0). Needs \"condition_keys\" in qm_features.",
        "properties": props
    })
}

/// A `place` list (on a condition, an ability, `[map]`): its objects from the catalogue the
/// checks use, so the two never differ.
fn place_schema(on: &str) -> serde_json::Value {
    let objects: Vec<&str> = crate::faction::vanilla::GAME_OBJECTS
        .iter()
        .map(|o| o.name)
        .collect();
    let at: Vec<&str> = crate::faction::vanilla::PLACE_AT
        .iter()
        .copied()
        .filter(|a| *a != "click" || on == "ability")
        .collect();
    let mut props = serde_json::json!({
        "object": { "enum": objects, "description": "One of the game's map objects, built as the game builds it, cover and all (prop, a crate without the mod, when only an image is given)." },
        "image": { "type": "string", "description": "A new image for it: an image file in the mod (or the name of an image in the game). The object keeps the game's image in the save, so a save opened without the mod shows the game's." },
        "destroyed": { "type": "string", "description": "The image it leaves when it is destroyed, as image. Only for standing objects (placeables)." },
        "count": { "type": "integer", "minimum": 1, "description": "How many (1)." },
        "at": { "oneOf": [ { "enum": at }, { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } ], "description": "Where they go: a place, or [x, y] on the map." },
        "spread": { "type": "number", "minimum": 0, "description": "How far from the place they are scattered (150 for more than one, else 0)." },
        "line": { "type": "boolean", "description": "One under another, gap apart, instead of scattered." },
        "gap": { "type": "number", "exclusiveMinimum": 0, "description": "The distance between objects in a line (100; for car and the objects QuarterMaster builds, the length of the cover or wire they lay)." },
        "cover": cover_schema(),
        "aura": { "type": "object", "additionalProperties": false, "required": ["buff"], "properties": { "buff": { "type": ["string", "object"] }, "radius": { "type": "number", "exclusiveMinimum": 0 }, "targets": { "enum": ["allies", "enemies", "all"] } }, "description": "A buff held by the soldiers near it while it stands: { buff, radius (150), targets (allies) }." },
        "size": { "type": "number", "exclusiveMinimum": 0, "description": "Its size, as the game's (10: the image's own)." },
        "rotation": { "type": "number", "description": "Degrees." },
        "side": { "enum": ["allied", "axis"], "description": "Whose it is, for its aura and for the buffs it holds (allied)." },
        "time": { "oneOf": [ { "type": "number", "exclusiveMinimum": 0 }, { "const": "lasting" } ], "description": "A fire: seconds it burns, or \"lasting\" (the default): until rain or water puts it out. Needs \"fire\" in qm_features." },
        "spreads": { "type": "boolean", "description": "A fire: it spreads as the game's do." }
    });
    if on == "map" {
        if let Some(p) = props.as_object_mut() {
            p.insert(
                "where".into(),
                serde_json::json!({ "type": "object", "description": "Where it is put down: modes and not_modes (game modes, any mode), and in the Campaign steps, sectors, not_in." }),
            );
        }
    }
    serde_json::json!({
        "type": "array",
        "description": "Objects put on the map. Needs \"placed_objects\" in qm_features.",
        "items": { "type": "object", "additionalProperties": false, "properties": props }
    })
}

/// A turret's `gun` in `[vehicles]`.
fn turret_gun_schema() -> serde_json::Value {
    serde_json::json!({ "type": "object", "additionalProperties": false, "description": "A gun on it, fired at its target while the vehicle's gunner is in (crew): an ordnance (fires), a flamethrower (flame), else a machine gun rolled as the game rolls its own.", "properties": { "fires": { "type": "string", "description": "An ordnance id (a thrown, rifle or launcher one): each shot leaves as it from the muzzle. An id of this qm.toml's [[ordnance]], or \"<mod id>:<id>\" for another mod's." }, "damage": { "type": "number", "exclusiveMinimum": 0, "description": "A machine gun's hit on a soldier, in percent of the game's (100)." }, "burst": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2, "description": "[min, max] rounds a burst ([3, 6]; with fires [1, 1])." }, "interval": { "type": "number", "exclusiveMinimum": 0, "description": "Seconds between rounds in a burst (0.12)." }, "reload": { "type": "number", "exclusiveMinimum": 0, "description": "Seconds between bursts (1.5; with fires 4)." }, "ammo": { "type": "integer", "minimum": 1, "description": "Rounds it carries (no limit)." }, "muzzle": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from its pivot, as offset: where the rounds leave ([0, 0])." }, "cone": { "type": "number", "exclusiveMinimum": 0, "maximum": 180, "description": "Degrees its target must be within of where it points for it to fire (10)." }, "sound": { "type": "string", "description": "A game sound's name, or a new sound of the mod by its name: what each round sounds like (the game's machine-gun sounds)." }, "crew": { "enum": ["gunner", "driver", "any", "none"], "description": "Whose place has to be manned for it to fire: gunner (the default), driver, any (either), or none, for a vehicle that has no gunner. Needs \"vehicle_guns\" in qm_features." }, "flame": { "type": "object", "additionalProperties": false, "description": "A flamethrower in place of a machine gun: each round is a puff that sets those in it alight, in bursts of [8, 16] unless set; ammo is its fuel. {} takes every number as it is. Needs \"vehicle_guns\" in qm_features.", "properties": { "range": { "type": "number", "minimum": 1, "maximum": 5000, "description": "Pixels it reaches (300, as the game's flamethrower)." }, "cone": { "type": "number", "minimum": 0, "maximum": 85, "description": "Degrees either side of straight ahead (20)." }, "width": { "type": "number", "minimum": 0, "maximum": 500, "description": "Pixels either side at the nozzle (15)." }, "chance": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 a puff sets a soldier in it alight (35)." }, "friendly": { "type": "boolean", "description": "Its own side's soldiers burn too (true)." } } } } })
}

/// A vehicle's `dismounts` in `[vehicles]`.
fn dismounts_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "required": ["unit"],
        "additionalProperties": false,
        "description": "Soldiers who ride in the vehicle and get out at the front, one at a time as it meets the enemy, as the game's trucks drop theirs. A vehicle that stops for infantry instead never drops them: the enemy's Panzer IV, StuG and Tiger, and its Sd.Kfz. 222, flak tank and Kubelwagen while their gun is manned.",
        "properties": {
            "unit": { "type": "string", "description": "Their unit. For an Allied vehicle: base, grunt, para or french (the soldiers the game makes for its AI). For an Axis one: base, officer, volks, ss, fj, feld, luft, jager, vg, crew or frie. For all, either side's." },
            "count": { "oneOf": [{ "type": "integer", "minimum": 1 }, { "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 2, "maxItems": 2 }], "description": "How many ride in it as it comes: a number, or [min, max] drawn each time. Unset: as many as the game puts in it (none in a vehicle the game sends empty). The game fills a deuce again when the player calls it in or it crosses on a road, so count is lost there." },
            "gibs": { "type": "number", "minimum": 0, "maximum": 100, "description": "Of those still in it when it is destroyed, how many in 100 are blown apart; the rest leave a body (25, as in the game's trucks). Needs \"vehicle_guns\" in qm_features." }
        }
    })
}

/// `[map_types.<id>]`: the buildings, layouts, roads, backgrounds and builders the checks use.
/// A place entry's cover: its value, false for none, or a shape of the game's.
fn cover_schema() -> serde_json::Value {
    serde_json::json!({ "oneOf": [ { "const": false }, { "type": "number", "minimum": 0, "maximum": 100 }, { "type": "object", "additionalProperties": false, "properties": { "shape": { "enum": ["sides", "box", "round"] }, "value": { "type": "number", "minimum": 0, "maximum": 100 }, "width": { "type": "number", "minimum": 0 }, "length": { "type": "number", "minimum": 0 }, "radius": { "type": "number", "minimum": 0 }, "gap": { "type": "number", "minimum": 0 } } } ], "description": "Its cover: its value (0 to 100), false for none, or { shape, value, width, length, radius, gap }." })
}

/// A where block: game modes, and in the Campaign steps and sectors.
fn where_schema(what: &str) -> serde_json::Value {
    let sectors: Vec<&str> = crate::faction::vanilla::SECTORS
        .iter()
        .map(|s| s.0)
        .collect();
    let numbers: Vec<String> = (1..=sectors.len()).map(|n| n.to_string()).collect();
    serde_json::json!({ "type": "object", "additionalProperties": false, "description": what, "properties": { "modes": { "type": "array", "items": { "anyOf": [{ "enum": ["campaign", "mazocore", "classic", "rush", "trench", "hasty", "close_protection", "special_operation", "proper_planning", "last_stand", "airborne_challenge", "event"] }, { "type": "string", "pattern": "^event:.+$" }] }, "description": "The game modes it holds in; event is any special event, event:<name> one." }, "not_modes": { "type": "array", "items": { "anyOf": [{ "enum": ["campaign", "mazocore", "classic", "rush", "trench", "hasty", "close_protection", "special_operation", "proper_planning", "last_stand", "airborne_challenge", "event"] }, { "type": "string", "pattern": "^event:.+$" }] }, "description": "Game modes it never holds in." }, "steps": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2, "description": "[from, to], both included." }, "sectors": { "description": format!("The Campaign sectors it holds in, by number (1 to {}) or name: a list, or a table of sector to \"always\" or a weight there.", sectors.len()), "oneOf": [{ "type": "array", "minItems": 1, "items": { "oneOf": [{ "type": "integer", "minimum": 1, "maximum": sectors.len() }, { "enum": sectors }] } }, { "type": "object", "minProperties": 1, "propertyNames": { "pattern": format!("^({})$", numbers.iter().map(String::as_str).chain(sectors.iter().copied()).collect::<Vec<_>>().join("|")) }, "additionalProperties": { "oneOf": [{ "const": "always" }, { "type": "number", "minimum": 0 }] } }] }, "not_in": { "description": "Sectors it never holds in.", "type": "array", "items": { "oneOf": [{ "type": "integer", "minimum": 1, "maximum": sectors.len() }, { "enum": sectors }] } } } })
}

/// A rooftops table, the map type's or a group's: what stands on a roof, holding the high ground.
fn rooftops_schema(what: &str) -> serde_json::Value {
    let buildings: Vec<&str> = crate::faction::maps::MAP_BUILDINGS
        .iter()
        .map(|b| b.0)
        .collect();
    serde_json::json!({
        "type": "object",
        "description": what,
        "additionalProperties": false,
        "properties": {
            "chance": { "type": "integer", "minimum": 0, "maximum": 100, "description": "Each building with a roof has one at this chance in 100 (50)." },
            "on": { "type": "array", "items": { "enum": buildings }, "description": "Only these buildings." },
            "object": { "type": "string", "description": "One of the game's map objects (not a building)." },
            "image": { "type": "string", "description": "An image for it: a file in the mod or a game image's name." },
            "size": { "type": "number", "exclusiveMinimum": 0, "description": "Its size as the game's (10: the image's own)." },
            "rotation": { "type": "number", "description": "Degrees." },
            "cover": cover_schema(),
            "buff": { "oneOf": [ { "type": "string" }, { "const": false } ], "description": "The buff held there (highGround), or false for none." },
            "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How near a soldier holds it (80)." }
        }
    })
}

fn map_types_schema() -> serde_json::Value {
    use crate::faction::maps;
    let buildings: Vec<&str> = maps::MAP_BUILDINGS.iter().map(|b| b.0).collect();
    let builders: Vec<&str> = crate::faction::vanilla::MAP_BUILDERS
        .iter()
        .map(|b| b.0)
        .collect();
    let count = |d: &str| serde_json::json!({ "type": "integer", "minimum": 0, "description": d });
    let x = |d: &str| serde_json::json!({ "type": "integer", "minimum": 0, "description": d });
    let mut objects = place_schema("map");
    if let Some(props) = objects
        .pointer_mut("/items/properties")
        .and_then(|p| p.as_object_mut())
    {
        for k in ["at", "spread", "line", "where"] {
            props.remove(k);
        }
    }
    if let Some(o) = objects.as_object_mut() {
        o.insert(
            "description".into(),
            serde_json::json!("Objects scattered over the map where it is clear, as [map] place entries without at, spread, line or where."),
        );
    }
    serde_json::json!({
        "type": "object",
        "description": "Kinds of battle map built from the game's own pieces, for any mod: ground spots and mud, roads, buildings in a layout (scatter, rows or blocks of streets), rooftops that hold the high ground, trees, rocks, hedges and objects. A Campaign map names one as its builder ([campaign] maps, builder = \"<key>\"); [map] types draws one for Classic. The same seed builds the same map. Needs \"map_types\" in qm_features. See the modding wiki's Map types page: https://gamiseus.github.io/wiki/map-types/",
        "propertyNames": { "pattern": "^[A-Za-z_][A-Za-z0-9_]*$" },
        "additionalProperties": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "name": { "type": "string", "description": "Its name in the Mod Engine and messages (its key unless set)." },
                "length": { "type": "integer", "minimum": maps::MAP_LENGTH_RANGE.0, "maximum": maps::MAP_LENGTH_RANGE.1, "description": "The map's length in game pixels (the game's: 12600); a Campaign battle's own modifier still stretches it." },
                "height": { "type": "integer", "minimum": maps::MAP_HEIGHT_RANGE.0, "maximum": maps::MAP_HEIGHT_RANGE.1, "description": "The map's height in game pixels (720: the game's). The map type's pieces and groups fill the height; a battle uses more than the top 720 only with \"tall_maps\" in qm_features." },
                "start": { "enum": builders, "description": "One of the game's map builders run first (the roer river, the beach's bunker and wire); the type's pieces go on top. The landing is never played." },
                "background": { "enum": maps::MAP_BACKGROUNDS, "description": "One of the game's backgrounds; the battle's own unless set. A new one is sprites.bg." },
                "snow": { "oneOf": [{"type": "boolean"}, {"const": "patchy"}], "description": "The map's snow; the battle's own unless set. true: snowy ground and snow falling at any step, with no grass or mud patches. \"patchy\": the same, with the map's patches and mud left on. false: no snow, and plain ground where the game's would be snowy. A map's own background wins." },
                "sprites": { "type": "object", "description": "Images held while this is the map: a game image's name = a file in the mod, or { file, size, scale, like, offset, rotate, flip, draw_size }." },
                "ground": {
                    "type": "object",
                    "additionalProperties": false,
                    "description": "What lies on the ground, by how many over the whole map: patches of the game's ground images, mud, leaves, flowers and plants.",
                    "properties": {
                        "spots": count("Patches of the game's ground images (50)."),
                        "mud": count("Mud patches (none)."),
                        "leaves": count("Fallen leaves (none)."),
                        "flowers": count("Flowers (none)."),
                        "plants": count("Plants (none).")
                    }
                },
                "roads": {
                    "type": "array",
                    "description": "Roads top to bottom, as the game's, at random x between from and to; with along, roads along the map from from to to.",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "kind": { "enum": maps::MAP_ROADS, "description": "dirt (the default), cobble or rail (a railway, which brings no vehicles)." },
                            "count": { "type": "integer", "minimum": 0, "maximum": 20, "description": "How many (1); at least 300 apart." },
                            "from": x("The leftmost x (700; along: 0)."),
                            "to": x("The rightmost x (the length less 300; along: the length)."),
                            "along": { "type": "boolean", "description": "A road along the map, left to right, where it crosses the roads down it (false)." },
                            "rows": { "type": "array", "items": { "type": "integer", "minimum": 80, "maximum": 65455 }, "description": "along: the y of each road, 80 to the map's height less 80; at random 200 apart unless set." }
                        }
                    }
                },
                "buildings": {
                    "type": "array",
                    "description": "Buildings of one kind (or a few, mixed) each, laid out between from and to, each with the game's floors, cover and roof. A building whose structure profile has doors is turned so a door faces a street, or an alley between it and the next building.",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["object"],
                        "properties": {
                            "object": { "oneOf": [{ "enum": buildings }, { "type": "array", "minItems": 1, "items": { "enum": buildings } }], "description": "A building, or a list of them: one is picked for each place. In blocks, the largest sets the grid, each building is centred across its place, and the top and bottom rows are set toward the middle of the map." },
                            "count": { "type": "integer", "minimum": 1, "description": "How many (1)." },
                            "layout": { "enum": maps::MAP_LAYOUTS, "description": "scatter (anywhere clear, the default), rows (lines across the map at rows' y) or blocks (a grid with a street between columns)." },
                            "from": x("The leftmost x (700)."),
                            "to": x("The rightmost x (the length less 300)."),
                            "gap": { "type": "integer", "minimum": 0, "description": "Space kept between buildings (60). scatter also keeps it from roads, up to 60; rows keep 10 from roads and from other entries' buildings. In blocks, 10 at most is kept from other buildings, so 0 puts them wall to wall." },
                            "rows": { "type": "array", "items": { "type": "integer" }, "description": "rows: the y of each row (a quarter and three quarters of the height); blocks: the y of each row of blocks (as many as fit)." },
                            "street": { "enum": ["dirt", "cobble", "none"], "description": "blocks: the road between columns (cobble)." },
                            "street_width": { "type": "integer", "minimum": 0, "description": "blocks: the space between columns (160, or 80 with no street); at least 120 with a street." },
                            "cross_streets": { "type": "boolean", "description": "blocks: streets along the map between the rows of blocks too, crossing those down it (false)." },
                            "section": { "type": "integer", "minimum": 1, "description": "blocks: how many columns stand side by side, gap apart, before a street (1)." },
                            "vacant": { "type": "integer", "minimum": 0, "maximum": 100, "description": "The chance in 100 that a building's place is left an empty lot (0)." }
                        }
                    }
                },
                "rooftops": rooftops_schema("A spot on buildings with a roof where whoever stands holds the high ground: an object there (sandbags unless an image or object is given) with an aura of the game's highGround buff."),
                "trees": count("How many of the game's trees over the whole map, the kind its ground has (none)."),
                "rocks": count("How many of the game's rocks over the whole map (none)."),
                "hedges": count("How many hedges over the whole map (none). A hedge lays nothing: it pulls the trees and rocks within 800 of it into a line, so it needs trees or rocks."),
                "objects": objects,
                "groups": { "type": "object", "description": "Groups of objects, trees, rocks and decals put down by rules after the keys above. Needs \"map_groups\" in qm_features.", "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" }, "additionalProperties": { "$ref": "#/definitions/map_group" } },
                "areas": crate::faction::ground::areas_schema(where_schema("Only where this holds: game modes, and in the Campaign steps and sectors.")),
                "fixed": { "type": "array", "description": "Pieces put down where given, before the groups, which keep off them: each a group member's keys (object, tree, rock, image, as, layer, prefab, cover, light, where, state, buffs and the rest) with x, y, rotation and scale. Needs \"map_groups\" in qm_features.", "items": {
                    "type": "object", "required": ["x", "y"], "properties": {
                        "x": { "type": "number", "description": "Pixels along from the map's start." },
                        "y": { "type": "number", "description": "Pixels down from the top edge (0 to the map's height, 720 unless set)." },
                        "rotation": { "type": "number", "description": "Degrees; a prefab turns as one. Unset, 0, or for a building the turn the game's builder gives it with its floors." },
                        "scale": { "type": "number", "exclusiveMinimum": 0, "description": "How big, 1 being its usual size." },
                        "group": { "type": "string", "description": "A slot one of this group's members fills, picked by their weights for each seed, in place of a piece of its own. A group with count = 0 is put down only here." },
                        "chance": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that it goes down (100)." },
                        "spread": { "type": "number", "minimum": 0, "description": "Moved up to this many pixels from x, y, for each seed (0)." },
                        "rotation_jitter": { "type": "number", "minimum": 0, "description": "Turned up to this many degrees either way, for each seed (0)." },
                        "set": { "type": "string", "description": "A set the Mod Engine's map editor files it under; the game doesn't read it." },
                        "name": { "type": "string", "description": "Its name, for another placement's link." },
                        "link": { "type": "object", "additionalProperties": false, "required": ["to"], "description": "Put beside another placement's piece as it went down, whatever its size: side, gap and offset from that piece's box, turned rotation degrees from it, and pick the same, a different or any member of its group. With that one not put down, it goes at its own x, y.", "properties": {
                            "to": { "type": "string", "description": "The name of the placement it goes beside." },
                            "side": { "enum": maps::MAP_LINK_SIDES, "description": "Which side of that piece: right (the default), left, above or below." },
                            "gap": { "type": "number", "description": "Pixels between the two pieces' boxes (0)." },
                            "offset": { "type": "number", "description": "Pixels along that side from its middle: down for right and left, right for above and below (0)." },
                            "rotation": { "type": "number", "description": "Degrees added to that piece's turn; unset, its own rotation." },
                            "pick": { "enum": maps::MAP_LINK_PICKS, "description": "With a group: any of its members (the default), the same one as that piece, or a different one." } } } } } }
            }
        }
    })
}

/// A condition's `objective`: the kinds and places the checks use.
fn objective_schema() -> serde_json::Value {
    let at = crate::faction::vanilla::OBJECTIVE_AT;
    let named = serde_json::json!({ "enum": at });
    let point = serde_json::json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 });
    let mut object = place_schema("condition")
        .get("items")
        .cloned()
        .unwrap_or_default();
    if let Some(props) = object.get_mut("properties").and_then(|p| p.as_object_mut()) {
        props.insert("at".into(), serde_json::json!({ "oneOf": [ { "enum": at }, { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } ], "description": "Where the object goes: a place (front unless set), or [x, y] on the map." }));
        props.insert(
            "count".into(),
            serde_json::json!({ "const": 1, "description": "A target is one object." }),
        );
    }
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["kind"],
        "description": "What the squad has to do in the battle: the battle's XP is multiplied by reward (2) when it is met and by fail (0) when it is not. Needs \"objectives\" in qm_features.",
        "properties": {
            "kind": { "enum": crate::faction::vanilla::OBJECTIVE_KINDS, "description": "reach (a soldier of the squad within the radius of the target), hold (the squad there with no enemy, for seconds in all), destroy (the target object destroyed), timer (the battle won within minutes), carry (the game's supply crate, laid at from, brought to the target or, with none, carried as the battle is won), escort (a soldier or vehicle that starts at from and goes to the target; failed if it dies), clear (no enemy within the radius for seconds on end)." },
            "target": { "oneOf": [ named.clone(), point.clone(), object ], "description": "Where: a place, [x, y] on the map, or one object put down there (a place entry), which marks it, and which destroy destroys." },
            "radius": { "type": "number", "exclusiveMinimum": 0, "description": "How near the target counts (150)." },
            "minutes": { "type": "number", "exclusiveMinimum": 0, "description": "The time it has from the start of the battle: failed when they run out. A timer's time to win in." },
            "seconds": { "type": "number", "exclusiveMinimum": 0, "description": "hold: how long the spot is held, in all; clear: how long it stays clear, on end." },
            "reward": { "type": "number", "minimum": 0, "description": "The battle's XP is multiplied by this when it is met (2)." },
            "fail": { "type": "number", "minimum": 0, "description": "The battle's XP is multiplied by this when it is not (0)." },
            "text": { "type": "string", "description": "A line on screen as the battle starts." },
            "met_text": { "type": "string", "description": "The line on screen when it is met (\"Objective met: \" and the condition's title)." },
            "failed_text": { "type": "string", "description": "The line on screen when it is failed (\"Objective failed: \" and the condition's title)." },
            "from": { "oneOf": [ named, point ], "description": "carry: where the crate lies; escort: where the escort starts (start)." },
            "unit": { "type": "string", "description": "escort: the escorted soldier's unit (base)." },
            "vehicle": { "type": "string", "description": "escort: a vehicle tag, escorted instead of a soldier." },
            "name": { "type": "string", "description": "escort: the escorted soldier's name." }
        }
    })
}

fn qm_toml_schema_long_form() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "QuarterMaster Patch Manifest (qm.toml)",
        "description": "In-memory Lua patch definitions for QuarterMaster.",
        "type": "object",
        "required": ["manifest"],
        "definitions": {
            "rung": {
                "type": "object",
                "description": "A place on another patch's code (within) or in the whole file. See the modding wiki's Working with other mods page: https://gamiseus.github.io/wiki/working-with-other-mods/",
                "properties": {
                    "within": { "type": "string", "description": "The other patch, as \"mod_id:patch_id\"." },
                    "edge": { "type": "string", "enum": ["start", "end"] },
                    "pattern": { "type": "string" },
                    "exact": { "type": "boolean", "default": false },
                    "nth": { "type": "integer", "minimum": 1 },
                    "position": { "type": "string", "enum": ["before", "after"] },
                    "b_site": { "type": "integer", "minimum": 0 },
                    "check": { "type": "string" },
                    "b_fp": {
                        "type": "object",
                        "description": "The other patch's content when the rung was made.",
                        "required": ["anchor", "payload", "source", "ordinal"],
                        "properties": {
                            "v": { "type": "integer" },
                            "anchor": { "type": "string" },
                            "payload": { "type": "string" },
                            "source": { "type": "string" },
                            "ordinal": { "type": "integer" },
                            "mod_version": { "type": "string" }
                        }
                    }
                }
            },
            "site": {
                "type": "object",
                "required": ["context"],
                "properties": {
                    "context": { "type": "string" },
                    "ordinal": { "type": "integer", "minimum": 1 }
                }
            },
            "override": {
                "type": "object",
                "required": ["patch"],
                "additionalProperties": false,
                "properties": {
                    "patch": { "type": "string", "description": "The patch to change, as \"mod_id:patch_id\"." },
                    "fingerprint": {
                        "type": "object",
                        "required": ["anchor", "payload"],
                        "properties": {
                            "anchor": { "type": "string" },
                            "payload": { "type": "string" },
                            "source": { "type": "string" },
                            "ordinal": { "type": "integer" }
                        }
                    },
                    "disable": { "type": "boolean", "default": false },
                    "priority": { "type": "integer" },
                    "before": { "type": "array", "items": { "type": "string" } },
                    "after": { "type": "array", "items": { "type": "string" } },
                    "anchors": { "type": "array", "items": { "$ref": "#/definitions/rung" } },
                    "sites": { "type": "array", "items": { "$ref": "#/definitions/site" } },
                    "replace_anchors": { "type": "boolean", "default": false },
                    "apply_as": { "type": "string", "enum": ["literal", "edits"] },
                    "skip_hunks": {
                        "type": "array",
                        "description": "Edits of the \"at\" patch that do not run, so another patch's change to the same lines stays. The patch then runs as separate edits.",
                        "items": { "$ref": "#/definitions/hunk" }
                    },
                    "stack_below": { "type": "string", "description": "At a shared line, put this patch's block below this patch's block, as \"mod_id:patch_id\"." },
                    "stack_above": { "type": "string", "description": "At a shared line, put this patch's block above this patch's block, as \"mod_id:patch_id\"." },
                    "stack_site": { "$ref": "#/definitions/site", "description": "The game's line the stack rule is for. Every line where both blocks meet when absent." },
                    "stack_side": { "type": "string", "enum": ["before", "after"], "description": "The side of that line. Both sides when absent." }
                }
            },
            "hunk": {
                "type": "object",
                "description": "One edit of an \"at\" patch.",
                "required": ["fp", "vanilla", "ordinal"],
                "properties": {
                    "fp": {
                        "type": "object",
                        "description": "The patch's content when the choice was made.",
                        "required": ["anchor", "payload"],
                        "properties": {
                            "anchor": { "type": "string" },
                            "payload": { "type": "string" },
                            "source": { "type": "string" },
                            "ordinal": { "type": "integer" }
                        }
                    },
                    "vanilla": { "type": "string", "description": "The edit's pattern lines, trimmed, one per line." },
                    "ordinal": { "type": "integer", "minimum": 0, "description": "The edit's place among the patch's edits, from 0." },
                    "keep": { "type": "string", "description": "The patch whose change to these lines stays, as \"mod_id:patch_id\"." }
                }
            }
        },
        "properties": {
            "manifest": {
                "type": "object",
                "required": ["version"],
                "properties": {
                    "version": { "type": "string" },
                    "priority": {
                        "type": "integer",
                        "default": 50,
                        "description": "Ascending priority (lower numbers run first)."
                    },
                    "dump_lua": { "type": "boolean", "default": false }
                }
            },
            "publish": {
                "type": "object",
                "description": "Lists the mod on the QuarterMaster site and in the launcher's Browse tab. The game ignores this table. See the modding wiki's Packaging and publishing page: https://gamiseus.github.io/wiki/packaging-and-publishing/",
                "required": ["repository"],
                "properties": {
                    "repository": { "type": "string", "description": "The GitHub repository that publishes the mod, as \"owner/name\"." },
                    "asset": { "type": "string", "description": "The release file to install, a .zip or .qmpack. Without it, the first one in the release." },
                    "summary": { "type": "string", "maxLength": 200, "description": "One line for the mod list, at most 200 characters. Without it, the first line of the mod's description, shortened at a word when it is longer." },
                    "image": { "type": "string", "description": "A picture for the mod's card: a .png, .jpg, .jpeg, .webp or .gif in the mod's folder, at most 1 MB." },
                    "channel": { "type": "string", "enum": ["stable"] }
                }
            },
            "vars": {
                "type": "object",
                "additionalProperties": { "type": "string" }
            },
            "buffs": {
                "type": "object",
                "description": "Named soldier modifiers for any mod: a game buff to start from (like), time (seconds or \"lasting\"), the name shown when it runs out (name), stack, and the game's buff numbers (pin_resist, damage_resist, penetration, soft_skin_bonus, burst_bonus, detect_bonus, damage_bonus, incineration, bulk_bonus, heal_bonus, hawk_eye, head_shot, flamer, observing, stealth, reaction_bonus, skill_bonus, move_bonus, extinguish_bonus) and QuarterMaster's (plates 0 to 20, bullets stopped before their damage; morale_resist, bleed_resist and block_front 0 to 1; wall_pass_bonus and ammo_bonus -100 to 100; morale_damage -1 to 2; max_ammo_bonus -1 to 3, which need \"buff_numbers\" in qm_features; morale_per_second -100 to 100, which needs \"steady_morale\"). held_by (classes, units, ranks, vehicles, side) holds a buff on whoever matches; aura (radius, targets, self) gives it to those around its holder; both need \"buff_auras\" in qm_features. Map objects hold buffs too (held_by objects, trees, groups), an aura can grow with the holders in reach (scale, max) or reach objects (targets = \"objects\"), and the numbers cover, sight, blast_resist and burns go on objects and damage_per_second takes health each second; these need \"object_buffs\" in qm_features. Lua gives them with QM.Buffs.give, under \"<mod id>:<name>\" or the plain name. Needs \"buffs\" in qm_features. See the modding wiki's Buffs and perks page: https://gamiseus.github.io/wiki/buffs-and-perks/",
                "additionalProperties": {
                    "type": "object",
                    "properties": {
                        "like": { "type": "string" },
                        "name": { "type": "string" },
                        "time": { "oneOf": [{ "type": "number", "exclusiveMinimum": 0 }, { "const": "lasting" }] },
                        "stack": { "type": "boolean" },
                        "aura": { "type": "object", "description": "{ radius, targets, self, scale, max }: the holder gives the buff to the soldiers within radius (targets = \"objects\": to the objects); scale adds that share for each further holder in reach, up to max." },
                        "held_by": { "type": "object", "description": "{ classes, units, ranks, vehicles, side, objects, trees, groups }: who or what holds the buff." },
                        "drain": { "$ref": "#/definitions/cost", "description": "Taken each second while a soldier holds it, from his resources: { <resource> = amount }. Short, the buff comes off. Needs \"resources\" in qm_features." }
                    },
                    "additionalProperties": { "type": "number" }
                }
            },
            "conditions": {
                "type": "object",
                "description": "Battle conditions drawn for a Campaign battle, for any mod: a game condition by its name (its title in lower case with underscores: rainy_day, barrage, replacements ...) changes it; any other key is a new condition, \"<mod id>:<key>\" in Lua. title, text, icon (an image's name in the game, or an image file in the mod such as icons/party.png, which needs \"icon_files\" in qm_features), weight (1 for a game condition), remove, like (for a new condition: game conditions whose effects it has, names or numbers), buffs (allied, axis or both -> a buff held while it holds), vehicle_swap (tag -> another, \"none\" or weights), sprites (game image -> an image file in the mod, or { file, size or scale or like, offset, rotate, flip, draw_size }, shown while it holds, at the size of the image it stands in for unless a size is given; needs \"condition_sprites\" in qm_features), where (Campaign steps, sectors with \"always\" or a weight there, and not_in; needs \"campaign_where\" in qm_features), loot ([{ item, count, at }]) and ordnance ([{ id, count, at }]) as the battle starts, or through the battle with every, first, times and by (needs \"condition_call_ins\" in qm_features); at is start, front, enemy, anywhere, squad or line. bc_mods (the game's battle-condition numbers by name, such as allies_speed or night, added while it holds), darkness (0 for day to 1 for the game's full night) and blocks (call-ins refused while it holds: a list for the Allies, or allied, axis or both -> artillery, airstrike, spotter, supply, armour) need \"condition_keys\" in qm_features. place ([{ object, count, at, ... }]: objects put on the map as the battle starts) needs \"placed_objects\" in qm_features. objective ({ kind, target, radius, minutes, seconds, reward, fail, text, ... }: what the squad has to do, for the battle's XP times reward, or times fail when it is not done) needs \"objectives\" in qm_features. not_with: conditions never drawn on the same card (the game's by name, this file's by key, another mod's as <mod id>:<key>). Needs \"conditions\" in qm_features. See the modding wiki's Battle conditions page: https://gamiseus.github.io/wiki/battle-conditions/",
                "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "title": { "type": "string" },
                        "text": { "type": "string" },
                        "icon": { "type": "string" },
                        "weight": { "type": "number", "minimum": 0 },
                        "remove": { "type": "boolean" },
                        "like": { "oneOf": [{ "type": ["string", "integer"] }, { "type": "array", "items": { "type": ["string", "integer"] } }] },
                        "buffs": { "type": "object", "propertyNames": { "enum": ["allied", "axis", "both"] }, "additionalProperties": { "oneOf": [{ "type": "string" }, { "type": "object" }] } },
                        "vehicle_swap": { "type": "object", "additionalProperties": { "oneOf": [{ "type": "string" }, { "type": "object", "additionalProperties": { "type": "integer", "minimum": 0 } }] } },
                        "loot": { "type": "array", "items": { "type": "object", "required": ["item"], "additionalProperties": false, "properties": { "item": { "type": "string" }, "count": { "type": "integer", "minimum": 1 }, "at": { "enum": ["start", "front", "enemy", "anywhere"] } } } },
                        "ordnance": { "type": "array", "items": { "type": "object", "required": ["id"], "additionalProperties": false, "properties": { "id": { "type": "string" }, "count": { "type": "integer", "minimum": 1 }, "at": { "enum": ["start", "front", "enemy", "anywhere", "squad", "line"], "description": "Where: enemy (the default), front, start, anywhere, squad (around a soldier of the side fired on) or line (along the front line). As a battle starts, front and line are at the start line." }, "every": { "oneOf": [{ "type": "number", "minimum": 5 }, { "type": "array", "items": { "type": "number", "minimum": 5 }, "minItems": 2, "maxItems": 2 }], "description": "Seconds between call-ins, or [min, max]: it comes again and again through the battle. Needs \"condition_call_ins\" in qm_features." }, "first": { "type": "number", "minimum": 0, "description": "Seconds before the first call-in (one wait of every unless set)." }, "times": { "type": "integer", "minimum": 1, "description": "How many times it comes at most (all battle long unless set)." }, "by": { "enum": ["allied", "axis"], "description": "Whose it is: allied (the player's, the default) or axis (the enemy's: the Stuka and Ju 52 fly it)." } } } },
                        "where": where_schema("Where it is drawn: modes and not_modes (game modes, by QM.Mode.name()), and in the Campaign steps (player.gainz, one per battle won, two at the first try), sectors (by number 1 to 20 or name; a list, or sector -> \"always\" or a weight there) and not_in. Outside a Campaign only modes and not_modes count. Needs \"campaign_where\" in qm_features."),
                        "bc_mods": condition_bc_mods_schema(),
                        "place": place_schema("condition"),
                        "objective": objective_schema(),
                        "not_with": { "type": "array", "items": { "type": "string" }, "description": "Conditions never drawn on the same card as this one: the game's by name (rainy_day), this file's by key, another mod's as <mod id>:<key>." },
                        "darkness": {"type": "number", "minimum": 0, "maximum": 1, "description": "The battle drawn dark: 0 is day, 1 as the game's night. Drawing only; bc_mods night = 1 brings the night's sight and other rules. Needs \"condition_keys\" in qm_features."},
                        "blocks": {"description": "Call-ins refused while the condition holds: a list (the Allies'), or allied, axis and both lists. Needs \"condition_keys\" in qm_features.", "oneOf": [{"type": "array", "items": {"enum": ["artillery", "airstrike", "spotter", "supply", "armour"]}}, {"type": "object", "additionalProperties": false, "properties": {"allied": {"type": "array", "items": {"enum": ["artillery", "airstrike", "spotter", "supply", "armour"]}}, "axis": {"type": "array", "items": {"enum": ["artillery", "airstrike", "spotter", "supply", "armour"]}}, "both": {"type": "array", "items": {"enum": ["artillery", "airstrike", "spotter", "supply", "armour"]}}}}]},
                        "sprites": { "type": "object", "description": "Game image -> the image shown in its place while the condition holds: an image file in the mod, or a table with the file, its size and where it sits. Needs \"condition_sprites\" in qm_features.", "propertyNames": { "pattern": "^[A-Za-z_][A-Za-z0-9_]*$" }, "additionalProperties": { "oneOf": [{ "type": "string" }, { "type": "object", "required": ["file"], "additionalProperties": false, "properties": { "file": { "type": "string" }, "size": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 2, "description": "[width, height] in the game's pixels." }, "scale": { "type": "number", "exclusiveMinimum": 0, "description": "A fraction of the file's own pixel size." }, "like": { "type": "string", "description": "Another image global: shown at the size that one is shown at." }, "offset": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels to move the image, right and down, inside the place the game draws it." }, "rotate": { "type": "number", "description": "Degrees to turn the image about its middle, clockwise." }, "flip": { "type": "string", "enum": ["x", "y", "xy"], "description": "Mirror the image about its middle: x left-right, y up-down, xy both." }, "draw_size": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 2, "description": "[width, height] game pixels to draw the picture at inside its place, while the game's code still sees the original's size." } } }] } }
                    }
                }
            },
            "campaign": { "$ref": "#/definitions/campaign", "description": format!("The Campaign's maps, for any mod: snow (true, \"patchy\" or false), and maps, a list of entries with where (Campaign steps and sectors), builder (one of the game's map builders: {}), weight, snow and sprites (game image -> an image file in the mod, shown while the map holds). Step 1 on another builder than beach starts as any other battle. Needs \"campaign_maps\" in qm_features. length (the step that wins the war) and days (the day it is lost on) make a Campaign of another length, with the game's checks by step read on its scale; they need \"campaign_length\" as well. See the modding wiki's Campaign maps and waves page: https://gamiseus.github.io/wiki/campaign-maps-and-waves/", crate::faction::vanilla::MAP_BUILDERS.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")) },
            "abilities": {
                "type": "object",
                "description": "Commander abilities the player is offered, for any mod: a game ability by its name (reinforcements, spirit_of_the_29th, strategic_bombing, sherman, mortars, greyhound, supply_drop, spotter_plane, precision_strike, tactical_advantage, flanking, westpointer, informant, smoke_screen, wp_barrage, lets_go, anti_tank_support, airburst, ranger_training, dismiss, ambulance, m10, p38, p47, meat_grinder, ht105, french_resistance, para_drop, take_charge, land_mattress, howitzer, big_red_one, churchill, scrounger, priest) changes it; any other key is a new ability, \"<mod id>:<key>\" in Lua. name, text, icon (an image's name in the game, or an image file in the mod such as icons/party.png, which needs \"icon_files\" in qm_features), weight (1 for a game ability), remove, cooldown (seconds; 1800), what it does (ordnance: an artillery, air strike, drop or drone ordnance id called in on a clicked spot, or a guided round fired in at it from the side's edge of the screen; vehicle and minutes; buff and time, for every Allied soldier who is not down), sound, announce, and per_rarity (shots, minutes, cooldown, time, reveal, heal added per rarity tier). reveal (seconds every enemy is marked), heal ({ amount, radius, at }), reinforce ({ soldiers = [{ unit, class, count }], at }) and uses (a battle) need \"ability_kinds\" in qm_features; an ability's effects all happen. place ([{ object, count, at, ... }]: objects put on the map, at the clicked spot unless at says otherwise) needs \"placed_objects\" in qm_features, and \"ability_kinds\" too for the clicked spot. Needs \"abilities\" in qm_features. See the modding wiki's Commander abilities page: https://gamiseus.github.io/wiki/commander-abilities/",
                "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "name": { "type": "string" },
                        "text": { "type": "string" },
                        "icon": { "type": "string" },
                        "weight": { "type": "number", "minimum": 0 },
                        "remove": { "type": "boolean" },
                        "cooldown": { "type": "number", "minimum": 0 },
                        "ordnance": { "type": "string" },
                        "vehicle": { "type": "string" },
                        "minutes": { "type": "number", "minimum": 0 },
                        "buff": { "oneOf": [{ "type": "string" }, { "type": "object" }] },
                        "time": { "type": "number", "minimum": 0 },
                        "sound": { "type": "string" },
                        "announce": { "type": "string" },
                        "reveal": {"type": "number", "exclusiveMinimum": 0, "maximum": 600, "description": "Seconds every enemy soldier and vehicle is marked, stealth and camo taken off, as the spotter plane does (30 to 50). Needs \"ability_kinds\" in qm_features."},
                        "heal": {"type": "object", "additionalProperties": false, "description": "Allied soldiers healed around a spot: to their most health, or by amount. One healed above 10 gets up; one still down stops bleeding. Needs \"ability_kinds\" in qm_features.", "properties": {"amount": {"oneOf": [{"enum": ["full"]}, {"type": "number", "exclusiveMinimum": 0, "maximum": 1000}], "description": "\"full\" (the default) or health points."}, "radius": {"type": "number", "exclusiveMinimum": 0, "description": "How far from the spot (150)."}, "at": {"enum": ["click", "all", "start", "front", "squad", "line"], "description": "click (the default: the spot the player clicks), all (every soldier of the side), or a place."}}},
                        "reinforce": {"type": "object", "additionalProperties": false, "required": ["soldiers"], "description": "Soldiers of the player's side sent in, led by the AI: 40 at most. Needs \"ability_kinds\" in qm_features.", "properties": {"soldiers": {"type": "array", "minItems": 1, "items": {"type": "object", "additionalProperties": false, "properties": {"unit": {"enum": ["base", "sarge", "para", "french", "grunt"], "description": "Their unit (base)."}, "class": {"enum": ["rifle", "light", "gunner", "medic", "comms", "officer", "engy", "scout", "sniper", "commando", "sapper", "intel"], "description": "Their class, with its weapon (none, or a class that keeps its weapon: a random Allied gun)."}, "count": {"type": "integer", "minimum": 1, "maximum": 20, "description": "How many (1)."}}}}, "at": {"enum": ["start", "front", "squad", "line", "click"], "description": "Where they come: start (the default, then they walk to the front), front, squad, line, or click."}}},
                        "uses": {"type": "integer", "minimum": 1, "maximum": 99, "description": "How many times it can be used in a battle. Needs \"ability_kinds\" in qm_features."},
                        "volley": {"description": "Every Allied soldier, led by the player or not, with a volley weapon (a faction's weapon or kind with volley_stagger, or one QM.Weapons.set gives it) and an enemy in sight fires at the nearest one at once, the shots spread over the weapons' volley_stagger. true, or { weapons = [<weapon tags>], stagger = seconds } for those weapons. Needs \"era_weapons\" in qm_features.", "oneOf": [{"type": "boolean"}, {"type": "object", "additionalProperties": false, "properties": {"weapons": {"type": "array", "items": {"type": "string"}}, "stagger": {"type": "number", "minimum": 0, "maximum": 10}}}]},
                        "place": place_schema("ability"),
                        "per_rarity": {
                            "type": "object",
                            "propertyNames": { "enum": ["shots", "minutes", "cooldown", "time", "reveal", "heal", "soldiers"] },
                            "additionalProperties": { "type": "number" }
                        },
                        "cost": { "$ref": "#/definitions/cost", "description": "What using it costs, from the commander's resources (scope = \"commander\"): { <resource> = amount }. Short, it is refused. Needs \"resources\" in qm_features." }
                    }
                }
            },
            "perks": {
                "type": "object",
                "description": "Perks a promoted soldier can draw, for any mod: a game perk by its name (slugger, collector, recon, inglorious_basterd, avenger, mentor, supply_enthusiast, golden_boy, mud_for_blood, liaison_officer, combat_pioneer, psyko, village_burner, shell_shocked, line_backer, oathkeeper, no_mercy, raider, unshaken, eye_for_an_eye, gunfighter) changes it; any other key is a new perk, \"<mod id>:<key>\" in Lua. name, text, icon (an image's name in the game, or an image file in the mod such as icons/party.png, which needs \"icon_files\" in qm_features), buff (held while he has the perk), weight (1 for a game perk), classes, and remove (a game perk is never drawn). Needs \"perks\" in qm_features. See the modding wiki's Buffs and perks page: https://gamiseus.github.io/wiki/buffs-and-perks/",
                "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "name": { "type": "string" },
                        "text": { "type": "string" },
                        "icon": { "type": "string" },
                        "buff": { "oneOf": [{ "type": "string" }, { "type": "object" }] },
                        "weight": { "type": "number", "minimum": 0 },
                        "classes": { "type": "array", "items": { "enum": ["rifle", "light", "gunner", "medic", "comms", "officer", "engy", "scout", "sniper", "commando", "sapper", "intel"] } },
                        "remove": { "type": "boolean" }
                    }
                }
            },
            "map": {
                "type": "object",
                "description": "The battle map, for any mod: place puts objects down at the start of every battle (each entry with a where block of its own if it should be only in some of the Campaign; needs \"placed_objects\" in qm_features), and types draws Classic's map from map types by weight (needs \"map_types\"). See the modding wiki's Map objects page: https://gamiseus.github.io/wiki/map-objects/",
                "additionalProperties": false,
                "properties": {
                    "place": place_schema("map"),
                    "types": {
                        "type": "array",
                        "description": "Classic's maps: a map type by weight in place of the game's open field. type is a key of [map_types], \"<mod id>:<key>\" for another mod's, or \"game\" for the game's own field.",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type"],
                            "properties": {
                                "type": { "type": "string" },
                                "weight": { "type": "number", "minimum": 0, "description": "Its chance against the others (1)." }
                            }
                        }
                    }
                }
            },
            "map_types": map_types_schema(),
            "sound_lines": {
                "type": "object",
                "description": "Sound lines, for any mod: a sound of the mod's own, one file or a set picked from by weight, played in place of one or more of the game's sounds. Needs \"sound_lines\" in qm_features; a sounds.toml in the mod's folder takes the same tables. See the modding wiki's Replacing art and sound page: https://gamiseus.github.io/wiki/replacing-art-and-sound/",
                "additionalProperties": crate::sounds::sound_line_schema()
            },
            "resources": crate::faction::resources::resources_schema("Amounts kept for each soldier or for the commander, for any mod: a battery, stamina, command points. Skills and weapons (QM.Skills, QM.Weapons) and abilities cost them (cost), buffs drain them (drain); short, the skill or ability is refused, the gun does not fire and the buff comes off. \"<mod id>:<key>\" in Lua, and the key alone when no other resource has it. Needs \"resources\" in qm_features. See the modding wiki's Resources page: https://gamiseus.github.io/wiki/resources/"),
            "bodies": crate::faction::bodies::bodies_schema(),
            "vehicles": {
                "type": "object",
                "description": "Game vehicles' numbers and behaviour for any mod, by vehicle tag, or all, allied, axis for every vehicle or a side's (a tag's own setting wins): stats (a number, or [min, max] rolled as it spawns), scale (multipliers), deflect and deflect_behind (percent of anti-tank explosions that glance off), swap (another vehicle, \"none\", or { tag = weight }), call_signs, wreck (an image file in the mod: the wreck the vehicle leaves, its own even where the game leaves another vehicle's; needs \"vehicle_wrecks\" in qm_features), overlays (images drawn on the vehicle over the game's own, following its body, its turret or its target; needs \"vehicle_overlays\" in qm_features), fires with muzzle (an ordnance id its main gun's shots leave as, guided or not; needs \"vehicle_shots\" in qm_features), turrets (turrets on its body, its turret or each other that travel with what they sit on, turn to targets and fire; needs \"vehicle_turrets\" in qm_features), and dismounts (soldiers of a unit who ride in it and get out at the front as it meets the enemy, as the game's trucks drop theirs). Needs \"vehicles\" in qm_features. See the modding wiki's Vehicle numbers page: https://gamiseus.github.io/wiki/vehicle-numbers/",
                "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "stats": {
                            "type": "object",
                            "propertyNames": { "enum": ["health", "max_health", "armor", "speed", "pivot_speed", "turret_speed", "turret_fov", "vehicle_fov", "detect_range", "skill", "morale", "max_morale", "reload_time", "at_dam", "cannon_ammo", "coax_damage", "coax_max_burst", "coax_max_burst_timer", "coax_current_ammo", "coax_max_ammo", "second_turret_damage", "second_turret_max_burst", "rockets", "max_rockets", "rockets_rof", "operational_timer", "no_fire_timer", "max_passengers", "smoke", "extinguisher", "small_arms_kill", "crew_hit"] },
                            "additionalProperties": { "oneOf": [{ "type": "number", "minimum": 0 }, { "type": "array", "items": { "type": "number", "minimum": 0 }, "minItems": 2, "maxItems": 2 }] }
                        },
                        "scale": {
                            "type": "object",
                            "propertyNames": { "enum": ["health", "max_health", "armor", "speed", "pivot_speed", "turret_speed", "turret_fov", "vehicle_fov", "detect_range", "skill", "morale", "max_morale", "reload_time", "at_dam", "cannon_ammo", "coax_damage", "coax_max_burst", "coax_max_burst_timer", "coax_current_ammo", "coax_max_ammo", "second_turret_damage", "second_turret_max_burst", "rockets", "max_rockets", "rockets_rof", "operational_timer", "no_fire_timer", "max_passengers", "smoke", "extinguisher", "small_arms_kill", "crew_hit"] },
                            "additionalProperties": { "type": "number", "minimum": 0 }
                        },
                        "deflect": { "type": "number", "minimum": 0, "maximum": 100 },
                        "deflect_behind": { "type": "number", "minimum": 0, "maximum": 100 },
                        "swap": { "oneOf": [{ "type": "string" }, { "type": "object", "additionalProperties": { "type": "integer", "minimum": 0 } }] },
                        "fixed_gun": { "type": "boolean", "description": "The main gun fixed in the hull, as the game's StuG has it: the whole vehicle turns to its target. The turret's image is drawn pointing as the hull does. For a vehicle with a main gun in a turret: sherman, stuart, churchill, m10, greyHound, panzer4, panther, tiger, puma. Needs \"vehicle_guns\" in qm_features." },
                        "wreck": { "type": "string", "description": "An image file in the mod, such as vehicles/m20/wreck.png: the wreck this vehicle leaves, shown in the box of the game's wreck for it. One vehicle's tag, not all, allied or axis. Needs \"vehicle_wrecks\" in qm_features." },
                        "overlays": {
                            "type": "array",
                            "description": "Images drawn on the vehicle over the game's own: a hatch, a machine gun that turns to its target, a rotor. The most specific entry that sets overlays gives the vehicle all of its own; [] takes them away. Needs \"vehicle_overlays\" in qm_features.",
                            "items": {
                                "type": "object",
                                "required": ["file"],
                                "additionalProperties": false,
                                "properties": {
                                    "file": { "type": "string", "description": "An image file in the mod." },
                                    "size": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 2, "description": "[width, height] in game pixels (the file's own size)." },
                                    "offset": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from the middle of the vehicle's image, right and down as the image lies in its file: where the overlay sits. It turns with what the overlay follows." },
                                    "pivot": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from the middle of the overlay: the point it turns about, which sits at offset (its middle)." },
                                    "spin": { "type": "number", "description": "Degrees a second it turns on its own, clockwise (a rotor)." },
                                    "follows": { "enum": ["body", "turret", "target"], "description": "What it turns with: body (the default), turret, or target (it turns by itself towards what the vehicle shoots at, else the nearest enemy within range)." },
                                    "layer": { "enum": ["above_body", "above_turret", "top"], "description": "Where it is drawn: over the body (the default), over the turret, or over every vehicle." },
                                    "when": { "enum": ["always", "moving", "stopped", "firing", "manned", "unmanned"], "description": "When it shows (always): moving, stopped, firing, or manned and unmanned (while the vehicle's gunner is in, or out)." },
                                    "gun": { "enum": ["any", "main", "coax"], "description": "firing: which gun's shots (any)." },
                                    "flash": { "type": "number", "exclusiveMinimum": 0, "description": "firing: the seconds it shows after each shot (0.15)." },
                                    "range": { "type": "number", "exclusiveMinimum": 0, "description": "target: how near an enemy it turns to, in game pixels (600)." },
                                    "turn_rate": { "type": "number", "exclusiveMinimum": 0, "description": "target: degrees a second it turns (180)." }
                                }
                            }
                        },
                        "fires": { "type": "string", "description": "An ordnance id (a thrown, rifle or launcher one): the main gun's shots leave as it from the muzzle, at the gun's target, guided or not; the game's hit roll is left to the round. An id of this qm.toml's [[ordnance]], or \"<mod id>:<id>\" for another mod's; \"\" is the game's gun again. The most specific entry that sets fires wins. Needs \"vehicle_shots\" in qm_features." },
                        "muzzle": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from the middle of the vehicle's image, right and down as the image lies in its file (its front is the bottom edge): where fires leaves the gun ([0, 0]). It turns with the turret." },
                        "turrets": {
                            "type": "array",
                            "description": "Turrets on the vehicle: each sits on the body, on the game's turret or on another turret, travels with it, and may turn to its own target and fire a gun. The most specific entry that sets turrets gives the vehicle all of its own; [] takes them away. Needs \"vehicle_turrets\" in qm_features.",
                            "items": {
                                "type": "object",
                                "required": ["id"],
                                "additionalProperties": false,
                                "properties": {
                                    "id": { "type": "string", "pattern": "^[A-Za-z0-9_-]+$", "description": "Its name among the vehicle's turrets, which a child's parent names. Not body or turret." },
                                    "parent": { "type": "string", "description": "What it sits on and travels with: body (the default), turret (the game's turret), or another turret's id. Turrets sit on turrets to any depth." },
                                    "file": { "type": "string", "description": "An image file in the mod. None: a mount with no picture, for the turrets on it or a gun." },
                                    "size": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 2, "description": "[width, height] in game pixels (the file's own size)." },
                                    "offset": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from its parent's pivot, right and down as the parent's image lies in its file (its front is the bottom edge): where its own pivot sits. The body's and the game turret's pivot is the middle of the vehicle." },
                                    "pivot": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] game pixels from the middle of its image: the point it turns about." },
                                    "facing": { "type": "number", "description": "Degrees from its parent's front it rests at, clockwise (0)." },
                                    "aims": { "enum": ["parent", "target"], "description": "parent (the default): it points as its parent does. target: it turns by itself to its own target." },
                                    "arc": { "type": "array", "items": { "type": "number", "minimum": -360, "maximum": 360 }, "minItems": 2, "maxItems": 2, "description": "aims = target: [from, to] degrees from where it rests that it may turn within, clockwise (all the way round)." },
                                    "turn_rate": { "type": "number", "exclusiveMinimum": 0, "description": "aims = target: degrees a second it turns (120)." },
                                    "range": { "type": "number", "exclusiveMinimum": 0, "description": "How near an enemy it takes as a target, in game pixels: its parent turret's unless set (600 on the body or the game's turret)." },
                                    "targets": { "enum": ["any", "soldiers", "vehicles"], "description": "What it takes as a target: its parent turret's unless set (any on the body or the game's turret)." },
                                    "layer": { "enum": ["above_body", "above_turret", "top"], "description": "Where it is drawn: its parent's layer unless set (over the body for one on the body, over the turret for one on the game's turret). A parent is drawn before what sits on it." },
                                    "when": { "enum": ["always", "manned", "unmanned"], "description": "When its image shows: always (the default), manned or unmanned (while the vehicle's gunner is in, or out), such as a crewman in a hatch. Its gun fires only while the gunner is in either way." },
                                    "gun": turret_gun_schema()
                                }
                            }
                        },
                        "dismounts": dismounts_schema(),
                        "call_signs": { "type": "array", "items": { "type": "string" } }
                    }
                }
            },
            "strings": {
                "type": "object",
                "description": "Text the game draws, replaced where it is drawn: sector names, announcements, anything shown on screen, including text written into the game's code. \"OMAHA BEACH\" = \"KURSK\" replaces it wherever it appears in a text; { to = \"...\", whole = true } only a text that is exactly the key. Needs \"strings\" in qm_features. See the modding wiki's Replacing art and sound page: https://gamiseus.github.io/wiki/replacing-art-and-sound/",
                "additionalProperties": {
                    "oneOf": [
                        { "type": "string" },
                        {
                            "type": "object",
                            "required": ["to"],
                            "additionalProperties": false,
                            "properties": {
                                "to": { "type": "string" },
                                "whole": { "type": "boolean", "description": "Only a text that is exactly the key." }
                            }
                        }
                    ]
                }
            },
            "pools": {
                "type": "object",
                "description": "Random pools, for any mod: weapon pools (allied, allied_sniper, grunt, para, resistance, smg, axis, axis_crew) and item pools (loot: what a dead enemy drops; ammo_loot: the special ammo a loot_ammo drop becomes; supply: what a supply crate holds). Needs \"item_pools\" in qm_features. See the modding wiki's Loot and weapon pools page: https://gamiseus.github.io/wiki/loot-and-weapon-pools/",
                "propertyNames": { "enum": ["allied", "allied_sniper", "grunt", "para", "resistance", "smg", "axis", "axis_crew", "loot", "ammo_loot", "supply"] },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "add": { "type": "array", "items": { "type": "string" }, "description": "Weapon tags or item names that join the pool. One already in it, or added by two mods, comes up twice as often." },
                        "remove": { "type": "array", "items": { "type": "string" }, "description": "The game's entries taken out." },
                        "weights": { "type": "object", "additionalProperties": { "type": "integer", "minimum": 0 }, "description": "entry = n: in the pool n times; 0 takes it out." },
                        "only": { "type": "array", "items": { "type": "string" }, "description": "The whole pool, in place of the game's." }
                    }
                }
            },
            "sprites": {
                "type": "object",
                "description": "The size an image is shown at, and where it sits, by the name of its global (e.g. top_m1), whatever the file's resolution. A replaced image takes the original's size without a rule. See the modding wiki's Replacing art and sound page: https://gamiseus.github.io/wiki/replacing-art-and-sound/",
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "size": {
                            "type": "array",
                            "items": { "type": "number", "exclusiveMinimum": 0 },
                            "minItems": 2,
                            "maxItems": 2,
                            "description": "Width and height to show the image at, in the game's pixels."
                        },
                        "scale": {
                            "type": "number",
                            "exclusiveMinimum": 0,
                            "description": "A fraction of the image's own pixel size: 0.25 shows a 400x400 file at 100x100."
                        },
                        "like": {
                            "type": "string",
                            "description": "Show the image at the size another image global is shown at."
                        },
                        "new": {
                            "type": "boolean",
                            "description": "true for an image of the mod's that the game does not have; its name is not checked against the game's images."
                        },
                        "offset": {
                            "type": "array",
                            "items": { "type": "number" },
                            "minItems": 2,
                            "maxItems": 2,
                            "description": "Move the image by [x, y] game pixels, right and down, inside the place the game draws it. Needs \"sprite_transforms\" in qm_features."
                        },
                        "rotate": {
                            "type": "number",
                            "description": "Turn the image about its middle, in degrees clockwise. Needs \"sprite_transforms\" in qm_features."
                        },
                        "flip": {
                            "type": "string",
                            "enum": ["x", "y", "xy"],
                            "description": "Mirror the image about its middle: x left-right, y up-down, xy both. Needs \"sprite_transforms\" in qm_features."
                        },
                        "draw_size": {
                            "type": "array",
                            "items": { "type": "number", "exclusiveMinimum": 0 },
                            "minItems": 2,
                            "maxItems": 2,
                            "description": "Draw the picture at [width, height] game pixels inside its place, while the game's code still sees the original's size. Needs \"sprite_transforms\" in qm_features."
                        },
                        "variants": {
                            "type": "array",
                            "description": "Other images a map object drawn with this image may have, one picked by weight for each object as it first appears and kept in the save: file (a building: floor and roof), destroyed, weight, where. Needs \"map_variants\" in qm_features.",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "properties": {
                                    "file": { "type": "string", "description": "An image file in the mod, drawn at the size of the game's image." },
                                    "floor": { "type": "string", "description": "A building's floor: an image file in the mod." },
                                    "roof": { "type": "string", "description": "A building's roof: an image file in the mod." },
                                    "destroyed": { "type": "string", "description": "The image it leaves when a blast destroys it: an image file in the mod." },
                                    "weight": { "type": "number", "minimum": 0, "description": "Its chance against the others (1)." },
                                    "where": { "type": "object", "description": "Where it can be picked: modes and not_modes (game modes, any mode), and in the Campaign steps, sectors, not_in." }
                                }
                            }
                        },
                        "weight": {
                            "type": "number",
                            "minimum": 0,
                            "description": "The game's own image's chance against the variants (0: every object gets a variant). Needs \"map_variants\" in qm_features."
                        }
                    }
                }
            },
            "overrides": {
                "type": "array",
                "description": "Changes to other mods' patches. Every mod an entry names must be in this mod's requires.",
                "items": { "$ref": "#/definitions/override" }
            },
            "asset_choices": {
                "type": "array",
                "description": "Which source's file is used where two mods this mod requires replace the same sound, image or font. One entry per file.",
                "items": {
                    "type": "object",
                    "required": ["key", "winner"],
                    "additionalProperties": false,
                    "properties": {
                        "key": {
                            "type": "string",
                            "description": "The file: its folder and name in lowercase, without the extension (e.g. 'sounds/garand1')."
                        },
                        "group": {
                            "type": "string",
                            "description": "The group the file is listed under in the launcher's Assets view: its numbered set ('sounds/garand#') or its folder."
                        },
                        "winner": {
                            "type": "string",
                            "description": "A mod id, 'faction:<faction id>', or 'vanilla' for the game's own file."
                        },
                        "leaves_out": {
                            "type": "object",
                            "description": "For each other source (a mod id or 'faction:<faction id>'), what it does not load: a mod's 'assets/...' files, or the game names a faction leaves alone.",
                            "additionalProperties": { "type": "array", "items": { "type": "string" } }
                        }
                    }
                }
            },
            "patches": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "name": { "type": "string" },
                        "priority": { "type": "integer" },
                        "before": { "type": "array", "items": { "type": "string" } },
                        "after": { "type": "array", "items": { "type": "string" } },
                        "on_failure": {
                            "type": "string",
                            "enum": ["warn", "skip_patch", "skip_mod", "abort"],
                            "default": "warn"
                        },
                        "pattern": {
                            "type": "object",
                            "required": ["target", "pattern", "position", "payload"],
                            "properties": {
                                "id": { "type": "string" },
                                "name": { "type": "string" },
                                "target": {
                                    "oneOf": [
                                        { "type": "string" },
                                        { "type": "array", "items": { "type": "string" } }
                                    ]
                                },
                                "pattern": { "type": "string" },
                                "position": { "type": "string", "enum": ["at", "before", "after"] },
                                "payload": { "type": "string" },
                                "match_indent": { "type": "boolean", "default": false },
                                "times": { "type": "integer", "minimum": 1 },
                                "expect": { "type": "integer", "minimum": 1 },
                                "on_failure": { "type": "string", "enum": ["warn", "skip_patch", "skip_mod", "abort"] },
                                "anchors": { "type": "array", "items": { "$ref": "#/definitions/rung" } },
                                "sites": { "type": "array", "items": { "$ref": "#/definitions/site" } },
                                "apply_as": {
                                    "type": "string",
                                    "enum": ["literal", "edits"],
                                    "default": "literal",
                                    "description": "\"edits\" runs an \"at\" patch as separate edits next to the lines it keeps."
                                },
                                "stack": {
                                    "type": "string",
                                    "enum": ["first", "last"],
                                    "description": "Where this patch's block goes among the code other patches add at its line: \"first\" on top (it runs first), \"last\" at the bottom. A mod it needs stays above it."
                                },
                                "requires": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "description": "Patches this patch needs, by id, \"mod_id:patch_id\" or \"mod_id:*\". One in the same file runs first; when it did not apply, this patch is skipped."
                                }
                            }
                        },
                        "regex": {
                            "type": "object",
                            "required": ["target", "pattern", "position", "payload"],
                            "properties": {
                                "id": { "type": "string" },
                                "name": { "type": "string" },
                                "target": {
                                    "oneOf": [
                                        { "type": "string" },
                                        { "type": "array", "items": { "type": "string" } }
                                    ]
                                },
                                "pattern": { "type": "string" },
                                "position": { "type": "string", "enum": ["at", "before", "after"] },
                                "root_capture": { "type": "string" },
                                "payload": { "type": "string" },
                                "line_prepend": { "type": "string" },
                                "verbose": { "type": "boolean", "default": false },
                                "times": { "type": "integer", "minimum": 1 },
                                "expect": { "type": "integer", "minimum": 1 },
                                "on_failure": { "type": "string", "enum": ["warn", "skip_patch", "skip_mod", "abort"] },
                                "anchors": { "type": "array", "items": { "$ref": "#/definitions/rung" } },
                                "sites": { "type": "array", "items": { "$ref": "#/definitions/site" } },
                                "stack": {
                                    "type": "string",
                                    "enum": ["first", "last"],
                                    "description": "Where this patch's block goes among the code other patches add at its line: \"first\" on top (it runs first), \"last\" at the bottom. A mod it needs stays above it."
                                },
                                "requires": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "description": "Patches this patch needs, by id, \"mod_id:patch_id\" or \"mod_id:*\". One in the same file runs first; when it did not apply, this patch is skipped."
                                }
                            }
                        },
                        "copy": {
                            "type": "object",
                            "required": ["target", "position"],
                            "properties": {
                                "id": { "type": "string" },
                                "name": { "type": "string" },
                                "target": {
                                    "oneOf": [
                                        { "type": "string" },
                                        { "type": "array", "items": { "type": "string" } }
                                    ]
                                },
                                "position": { "type": "string", "enum": ["prepend", "append"] },
                                "sources": { "type": "array", "items": { "type": "string" } },
                                "payload": { "type": "string" }
                            }
                        },
                        "module": {
                            "type": "object",
                            "required": ["source", "name"],
                            "properties": {
                                "id": { "type": "string" },
                                "source": { "type": "string" },
                                "name": { "type": "string" },
                                "before": { "type": "string" },
                                "load_now": { "type": "boolean", "default": false }
                            }
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_outside_the_list_is_a_warning() {
        let with = |c: &str| {
            ModManifest::from_json_str(&format!(
                r#"{{"id": "m", "name": "M", "version": "1.0.0", "category": "{c}"}}"#
            ))
            .unwrap()
            .validate()
        };
        assert!(with("Visuals").is_empty(), "{:?}", with("Visuals"));
        let d = with("Visual");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].severity, DiagnosticSeverity::Warning);
        assert!(
            d[0].message
                .contains("'Visual' is not one of: Core, UI, Gameplay"),
            "{}",
            d[0].message
        );
        assert_eq!(
            generate_mod_json_schema()["properties"]["category"]["enum"],
            serde_json::json!(MOD_CATEGORIES)
        );
    }

    #[test]
    fn entry_patch_naming_another_file_is_a_warning() {
        let with = |extra: &str| {
            ModManifest::from_json_str(&format!(
                r#"{{"id": "m", "name": "M", "version": "1.0.0"{extra}}}"#
            ))
            .unwrap()
            .validate()
        };
        for quiet in [
            "",
            r#", "entry_patch": "qm.toml""#,
            r#", "entry_patch": "QM.toml""#,
            r#", "entry_patch": "quartermaster.toml""#,
        ] {
            assert!(with(quiet).is_empty(), "{quiet}: {:?}", with(quiet));
        }
        let d = with(r#", "entry_patch": "patches.toml""#);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].severity, DiagnosticSeverity::Warning);
        assert!(
            d[0].message.contains("'patches.toml' is never loaded"),
            "{}",
            d[0].message
        );

        let json =
            serde_json::to_value(ModManifest::new("m".into(), "M".into(), "1.0.0".into())).unwrap();
        assert!(json.get("entry_patch").is_none(), "{json}");
    }

    #[test]
    fn an_update_key_that_is_not_github_is_a_warning() {
        let with = |keys: &str| {
            ModManifest::from_json_str(&format!(
                r#"{{"id": "m", "name": "M", "version": "1.0.0", "update_keys": [{keys}]}}"#
            ))
            .unwrap()
            .validate()
        };
        assert!(with(r#""GitHub:owner/repo#Mod.zip""#).is_empty());
        let d = with(r#""Nexus:1234", "GitHub:owner/repo#Mod.zip""#);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].severity, DiagnosticSeverity::Warning);
        assert!(
            d[0].message.contains("'Nexus:1234' is not checked"),
            "{}",
            d[0].message
        );
    }

    #[test]
    fn an_id_the_site_cannot_list_is_a_warning() {
        let with = |id: &str| {
            ModManifest::from_json_str(&format!(
                r#"{{"id": "{id}", "name": "M", "version": "1.0.0"}}"#
            ))
            .unwrap()
            .validate()
        };
        assert!(with("example_mod-2").is_empty());
        assert!(with(&"a".repeat(64)).is_empty());
        for bad in ["exampleMod".to_string(), "a".repeat(65)] {
            let d = with(&bad);
            assert_eq!(d.len(), 1, "{bad}: {d:?}");
            assert_eq!(d[0].severity, DiagnosticSeverity::Warning);
            assert!(
                d[0].message.starts_with("Mod `id`")
                    && d[0]
                        .message
                        .contains("cannot be listed on the site's mod list"),
                "{}",
                d[0].message
            );
        }
    }

    #[test]
    fn normalizes_legacy_gspecialevents_and_tactical_overhaul() {
        let legacy_gse = r#"{
            "id": "g_special_events",
            "name": "GSpecialEvents",
            "version": "1.0.0",
            "description": "Special Events",
            "author": "Mud and Blood Modding Team",
            "priority": 80,
            "dependencies": ["gmenu", "gcore"]
        }"#;
        let m = ModManifest::from_json_str(legacy_gse).unwrap();
        assert_eq!(m.authors, vec!["Mud and Blood Modding Team"]);
        assert_eq!(m.load_priority, 80);
        assert_eq!(m.relationships.requires.get("gmenu").unwrap(), "*");
        assert_eq!(m.relationships.requires.get("gcore").unwrap(), "*");
        assert!(m.relationships.load_after.contains(&"gcore".to_string()));

        let legacy_to = r#"{
            "id": "tactical_overhaul",
            "name": "Tactical Overhaul",
            "version": "1.0.0",
            "authors": ["Community Mod Team"],
            "load_priority": 20,
            "dependencies": {
                "gcore": ">=1.0.0"
            },
            "update_keys": ["GitHub:Gamiseus/MnB-Mods#TacticalOverhaul.zip"]
        }"#;
        let m2 = ModManifest::from_json_str(legacy_to).unwrap();
        assert_eq!(m2.relationships.requires.get("gcore").unwrap(), ">=1.0.0");
        assert_eq!(
            m2.parsed_update_keys()[0],
            ParsedUpdateKey::GitHub {
                owner: "Gamiseus".to_string(),
                repo: "MnB-Mods".to_string(),
                asset: Some("TacticalOverhaul.zip".to_string()),
            }
        );
    }

    #[test]
    fn reads_feature_gates_and_leaves_them_out_when_unset() {
        let m = ModManifest::from_json_str(
            r#"{"id": "c", "name": "C", "version": "1.0.0", "min_qm": "1.1.0", "qm_features": ["overrides", "anchors"]}"#,
        )
        .unwrap();
        assert_eq!(m.min_qm.as_deref(), Some("1.1.0"));
        assert_eq!(m.qm_features, ["overrides", "anchors"]);
        assert!(m
            .validate()
            .iter()
            .all(|d| d.severity != DiagnosticSeverity::Error));
        let back = serde_json::to_value(&m).unwrap();
        assert_eq!(back["min_qm"], "1.1.0");
        assert_eq!(
            back["qm_features"],
            serde_json::json!(["overrides", "anchors"])
        );

        let plain =
            ModManifest::from_json_str(r#"{"id": "p", "name": "P", "version": "1.0.0"}"#).unwrap();
        assert_eq!(plain.min_qm, None);
        assert!(plain.qm_features.is_empty());
        let v = serde_json::to_value(&plain).unwrap();
        assert!(
            v.get("min_qm").is_none() && v.get("qm_features").is_none(),
            "{v}"
        );

        let silenced = ModManifest::from_json_str(
            r#"{"id": "s", "name": "S", "version": "1.0.0", "overrides": ["dead_code:love.keypressed"]}"#,
        )
        .unwrap();
        assert_eq!(silenced.overrides, ["dead_code:love.keypressed"]);
        assert_eq!(
            serde_json::to_value(&silenced).unwrap()["overrides"],
            serde_json::json!(["dead_code:love.keypressed"])
        );
        assert!(v.get("overrides").is_none(), "{v}");
        assert!(v.get("save_content").is_none(), "{v}");

        let weapons = ModManifest::from_json_str(
            r#"{"id": "w", "name": "W", "version": "1.0.0", "save_content": {"weapons": {"example_rifle": "k98"}}}"#,
        )
        .unwrap();
        assert_eq!(
            weapons.save_content.as_ref().unwrap().weapons["example_rifle"],
            "k98"
        );
        assert_eq!(
            serde_json::to_value(&weapons).unwrap()["save_content"]["weapons"]["example_rifle"],
            "k98"
        );

        let bad = ModManifest::from_json_str(
            r#"{"id": "b", "name": "B", "version": "1.0.0", "min_qm": "soon"}"#,
        )
        .unwrap();
        assert!(bad
            .validate()
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error && d.message.contains("min_qm")));
    }

    #[test]
    fn generates_and_writes_json_schemas() {
        let schemas_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("schemas");
        std::fs::create_dir_all(&schemas_dir).unwrap();

        let mod_schema = serde_json::to_string_pretty(&generate_mod_json_schema()).unwrap();
        std::fs::write(schemas_dir.join("mod.schema.json"), &mod_schema).unwrap();

        let qm_schema = serde_json::to_string_pretty(&generate_qm_toml_schema()).unwrap();
        std::fs::write(schemas_dir.join("qm.schema.json"), &qm_schema).unwrap();

        assert!(schemas_dir.join("mod.schema.json").exists());
        assert!(schemas_dir.join("qm.schema.json").exists());
    }

    #[test]
    fn the_qm_toml_schema_has_the_short_patch_lists_and_group() {
        let schema = generate_qm_toml_schema();
        for name in ["pattern", "regex", "copy", "module"] {
            let short = schema
                .pointer(&format!("/properties/{name}/items/properties"))
                .unwrap();
            let long = schema
                .pointer(&format!(
                    "/properties/patches/items/properties/{name}/properties"
                ))
                .unwrap();
            assert_eq!(short, long, "{name}");
            assert!(short.get("group").is_some(), "{name}");
        }
    }

    #[test]
    fn shared_patch_keys_are_in_the_patch_tables_not_beside_them() {
        // The loader reads a [[patches]] entry as exactly one table; a key beside it fails.
        let schema = generate_qm_toml_schema();
        let entry = schema.pointer("/properties/patches/items").unwrap();
        for key in ["id", "name", "priority", "before", "after", "on_failure"] {
            assert!(
                entry.pointer(&format!("/properties/{key}")).is_none(),
                "{key}"
            );
        }
        assert_eq!(entry["maxProperties"], 1);
        for kind in ["pattern", "regex", "copy"] {
            for key in ["priority", "before", "after", "on_failure"] {
                let at = format!("/properties/{kind}/items/properties/{key}");
                assert!(schema.pointer(&at).is_some(), "{at}");
            }
        }
        assert!(schema
            .pointer("/properties/module/items/properties/priority")
            .is_some());
    }
}
