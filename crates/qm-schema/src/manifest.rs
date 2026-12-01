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

fn default_entry_patch() -> String {
    "qm.toml".to_string()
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

    #[serde(default = "default_entry_patch")]
    pub entry_patch: String,

    /// SMAPI-style update keys, e.g. `["GitHub:Gamiseus/MnB-Mods#GCore.zip", "Nexus:1234"]`.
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
            game_version: Some(">=0.5.3".to_string()),
            entry_patch: default_entry_patch(),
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
        } else if !self
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "Mod `id` '{}' should only contain lowercase ASCII letters, digits, '_', or '-'.",
                self.id
            )));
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
                "description": "Unique lowercase identifier for the mod (e.g. 'example_mod')."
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
                "description": "Supported Mud and Blood version range (e.g. '>=0.5.3')."
            },
            "entry_patch": {
                "type": "string",
                "default": "qm.toml",
                "description": "Root patch manifest file (defaults to 'qm.toml')."
            },
            "update_keys": {
                "type": "array",
                "items": { "type": "string" },
                "description": "SMAPI-style update keys, e.g. 'GitHub:owner/repo#Asset.zip' or 'Nexus:1234'."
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
                "description": "What this mod adds that a save can hold, so the save still loads when the mod is off. See the modding wiki, Part 1, Saves and your mod: https://gamiseus.github.io/wiki/",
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
                "description": "Launcher check findings the author checked and silences, as '<check>:<name>' or '<check>:*', e.g. 'redefined_global:loadModSettings'. Not the qm.toml overrides. See the modding wiki, Part 7: https://gamiseus.github.io/wiki/"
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
    schema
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
                "description": "A place on another patch's code (within) or in the whole file. See the modding wiki, Part 7: https://gamiseus.github.io/wiki/",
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
                "description": "Lists the mod on the QuarterMaster site and in the launcher's Browse tab. The game ignores this table. See the modding wiki, Part 11: https://gamiseus.github.io/wiki/",
                "required": ["repository"],
                "properties": {
                    "repository": { "type": "string", "description": "The GitHub repository that publishes the mod, as \"owner/name\"." },
                    "asset": { "type": "string", "description": "The release file to install, a .zip or .qmpack. Without it, the first one in the release." },
                    "summary": { "type": "string", "maxLength": 140, "description": "One line for the mod list. Without it, the first line of the mod's description." },
                    "image": { "type": "string", "description": "A picture for the mod's card: a .png, .jpg, .webp or .gif in the mod's folder, at most 1 MB." },
                    "channel": { "type": "string", "enum": ["stable"] }
                }
            },
            "vars": {
                "type": "object",
                "additionalProperties": { "type": "string" }
            },
            "buffs": {
                "type": "object",
                "description": "Named soldier modifiers for any mod: a game buff to start from (like), time (seconds or \"lasting\"), the name shown when it runs out (name), stack, and the game's buff numbers (pin_resist, damage_resist, penetration, soft_skin_bonus, burst_bonus, detect_bonus, damage_bonus, incineration, bulk_bonus, heal_bonus, hawk_eye, head_shot, flamer, observing, stealth, reaction_bonus, skill_bonus, move_bonus, extinguish_bonus). Lua gives them with QM.Buffs.give, under \"<mod id>:<name>\" or the plain name. Needs \"buffs\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
                "additionalProperties": {
                    "type": "object",
                    "properties": {
                        "like": { "type": "string" },
                        "name": { "type": "string" },
                        "time": { "oneOf": [{ "type": "number", "exclusiveMinimum": 0 }, { "const": "lasting" }] },
                        "stack": { "type": "boolean" }
                    },
                    "additionalProperties": { "type": "number" }
                }
            },
            "conditions": {
                "type": "object",
                "description": "Battle conditions drawn for a Campaign battle, for any mod: a game condition by its name (its title in lower case with underscores: rainy_day, barrage, replacements ...) changes it; any other key is a new condition, \"<mod id>:<key>\" in Lua. title, text, icon (an image's name in the game), weight (1 for a game condition), remove, like (game conditions whose effects it has: names or numbers), buffs (allied, axis or both -> a buff held while it holds), vehicle_swap (tag -> another, \"none\" or weights), loot ([{ item, count, at }]) and ordnance ([{ id, count, at }]) as the battle starts; at is start, front, enemy or anywhere. Needs \"conditions\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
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
                        "ordnance": { "type": "array", "items": { "type": "object", "required": ["id"], "additionalProperties": false, "properties": { "id": { "type": "string" }, "count": { "type": "integer", "minimum": 1 }, "at": { "enum": ["start", "front", "enemy", "anywhere"] } } } }
                    }
                }
            },
            "abilities": {
                "type": "object",
                "description": "Commander abilities the player is offered, for any mod: a game ability by its name (reinforcements, spirit_of_the_29th, strategic_bombing, sherman, mortars, greyhound, supply_drop, spotter_plane, precision_strike, tactical_advantage, flanking, westpointer, informant, smoke_screen, wp_barrage, lets_go, anti_tank_support, airburst, ranger_training, dismiss, ambulance, m10, p38, p47, meat_grinder, ht105, french_resistance, para_drop, take_charge, land_mattress, howitzer, big_red_one, churchill, scrounger) changes it; any other key is a new ability, \"<mod id>:<key>\" in Lua. name, text, icon (an image's name in the game), weight (1 for a game ability), remove, cooldown (seconds; 1800), what it does (ordnance: an artillery, air strike or drop ordnance id called in on a clicked spot; vehicle and minutes; buff and time, for the whole squad), sound, announce, and per_rarity (shots, minutes, cooldown, time added per rarity tier). Needs \"abilities\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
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
                        "per_rarity": {
                            "type": "object",
                            "propertyNames": { "enum": ["shots", "minutes", "cooldown", "time"] },
                            "additionalProperties": { "type": "number" }
                        }
                    }
                }
            },
            "perks": {
                "type": "object",
                "description": "Perks a promoted soldier can draw, for any mod: a game perk by its name (slugger, collector, recon, inglorious_basterd, avenger, mentor, supply_enthusiast, golden_boy, mud_for_blood, liaison_officer, combat_pioneer, psyko, village_burner, shell_shocked, line_backer, oathkeeper, no_mercy, raider, unshaken, eye_for_an_eye, gunfighter) changes it; any other key is a new perk, \"<mod id>:<key>\" in Lua. name, text, icon (an image's name in the game), buff (held while he has the perk), weight (1 for a game perk), classes, and remove (a game perk is never drawn). Needs \"perks\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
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
            "vehicles": {
                "type": "object",
                "description": "Game vehicles' numbers and behaviour for any mod, by vehicle tag, or all, allied, axis for every vehicle or a side's (a tag's own setting wins): stats (a number, or [min, max] rolled as it spawns), scale (multipliers), deflect and deflect_behind (percent of direct anti-tank hits that glance off), swap (another vehicle, \"none\", or { tag = weight }) and call_signs. Needs \"vehicles\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
                "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "stats": {
                            "type": "object",
                            "propertyNames": { "enum": ["health", "max_health", "armor", "speed", "pivot_speed", "turret_speed", "turret_fov", "vehicle_fov", "detect_range", "skill", "morale", "max_morale", "reload_time", "at_dam", "cannon_ammo", "coax_damage", "coax_max_burst", "coax_max_burst_timer", "coax_current_ammo", "coax_max_ammo", "second_turret_damage", "second_turret_max_burst", "rockets", "max_rockets", "rockets_rof", "operational_timer", "no_fire_timer", "max_passengers", "smoke", "extinguisher"] },
                            "additionalProperties": { "oneOf": [{ "type": "number", "minimum": 0 }, { "type": "array", "items": { "type": "number", "minimum": 0 }, "minItems": 2, "maxItems": 2 }] }
                        },
                        "scale": {
                            "type": "object",
                            "propertyNames": { "enum": ["health", "max_health", "armor", "speed", "pivot_speed", "turret_speed", "turret_fov", "vehicle_fov", "detect_range", "skill", "morale", "max_morale", "reload_time", "at_dam", "cannon_ammo", "coax_damage", "coax_max_burst", "coax_max_burst_timer", "coax_current_ammo", "coax_max_ammo", "second_turret_damage", "second_turret_max_burst", "rockets", "max_rockets", "rockets_rof", "operational_timer", "no_fire_timer", "max_passengers", "smoke", "extinguisher"] },
                            "additionalProperties": { "type": "number", "minimum": 0 }
                        },
                        "deflect": { "type": "number", "minimum": 0, "maximum": 100 },
                        "deflect_behind": { "type": "number", "minimum": 0, "maximum": 100 },
                        "swap": { "oneOf": [{ "type": "string" }, { "type": "object", "additionalProperties": { "type": "integer", "minimum": 0 } }] },
                        "call_signs": { "type": "array", "items": { "type": "string" } }
                    }
                }
            },
            "strings": {
                "type": "object",
                "description": "Text the game draws, replaced where it is drawn: sector names, announcements, anything shown on screen, including text written into the game's code. \"OMAHA BEACH\" = \"KURSK\" replaces it wherever it appears in a text; { to = \"...\", whole = true } only a text that is exactly the key. Needs \"strings\" in qm_features. See the modding wiki, Part 2: https://gamiseus.github.io/wiki/",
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
                "description": "Random pools, for any mod: weapon pools (allied, allied_sniper, grunt, para, resistance, smg, axis, axis_crew) and item pools (loot: what a dead enemy drops; ammo_loot: the special ammo a loot_ammo drop becomes; supply: what a supply crate holds). Needs \"item_pools\" in qm_features. See the modding wiki, Part 3: https://gamiseus.github.io/wiki/",
                "propertyNames": { "enum": ["allied", "allied_sniper", "grunt", "para", "resistance", "smg", "axis", "axis_crew", "loot", "ammo_loot", "supply"] },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "add": { "type": "array", "items": { "type": "string" }, "description": "Weapon tags or item names that join the pool; one listed twice comes up twice as often." },
                        "remove": { "type": "array", "items": { "type": "string" }, "description": "The game's entries taken out." },
                        "weights": { "type": "object", "additionalProperties": { "type": "integer", "minimum": 0 }, "description": "entry = n: in the pool n times; 0 takes it out." },
                        "only": { "type": "array", "items": { "type": "string" }, "description": "The whole pool, in place of the game's." }
                    }
                }
            },
            "sprites": {
                "type": "object",
                "description": "The size an image is shown at, and where it sits, by the name of its global (e.g. top_m1), whatever the file's resolution. A replaced image takes the original's size without a rule. See the modding wiki, Part 2: https://gamiseus.github.io/wiki/",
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
