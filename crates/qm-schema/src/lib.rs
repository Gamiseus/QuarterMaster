#![recursion_limit = "256"]

/// The game's decompiled sources for tests: `QM_DECOMPILE`, else the workspace's `decompile_1.0a`
/// (this branch targets Mud and Blood 1.0, its 1.0a alpha). Expands in the calling crate, so no path of this
/// machine is built into a release.
#[macro_export]
macro_rules! dev_decompile {
    () => {
        $crate::dev_dir("QM_DECOMPILE", env!("CARGO_MANIFEST_DIR"), "decompile_1.0a")
    };
}

/// The game folder (`lua51.dll` and the rest) for tests: `QM_GAME_DIR`, else the workspace's
/// `game_1.0a`.
#[macro_export]
macro_rules! dev_game {
    () => {
        $crate::dev_dir("QM_GAME_DIR", env!("CARGO_MANIFEST_DIR"), "game_1.0a")
    };
}

#[doc(hidden)]
pub fn dev_dir(var: &str, manifest_dir: &str, default: &str) -> std::path::PathBuf {
    match std::env::var_os(var) {
        Some(p) if !p.is_empty() => p.into(),
        _ => std::path::Path::new(manifest_dir)
            .join("../../..")
            .join(default),
    }
}

pub mod config_schema;
pub mod faction;
pub mod manifest;
pub mod mod_index;
pub mod publish;
pub mod save_parser;
pub mod security;
pub mod sounds;
pub mod structures;
pub mod version;

pub use config_schema::{
    ConfigModeDef, ConfigOptionDef, ConfigOptionType, ConfigPageDef, ConfigValue, KeybindDef,
    ModConfigSchema, ModSettingsStore, ShowIfRule,
};
pub use manifest::{
    generate_mod_json_schema, generate_qm_toml_schema, DiagnosticSeverity, ManifestDiagnostic,
    ModManifest, ModRelationships, ParsedUpdateKey, ReleaseIndex, ReleaseModEntry, SaveContentDecl,
    CURRENT_SCHEMA_VERSION,
};
pub use mod_index::{IndexEntry, IndexFile, IndexVersion, Listing, INDEX_SCHEMA_VERSION};
pub use publish::{is_repo_name, PublishInfo};
pub use save_parser::{
    campaign_rank_title, classic_rank_title, compare_saves, mod_save_field, soldier_rank_title,
    trench_rank_title, ModSaveData, ReinforcementCardSummary, SaveComparison, SaveQmMeta,
    SaveSummary, SerDocument, SerTable, SerValue, SoldierSummary, MOD_SAVE_PREFIX,
};
pub use security::{
    sha256_hex, IntegrityManifest, IntegrityVerifyResult, SecurityCapability, SecurityFinding,
    SecurityScanReport,
};
pub use version::{
    evaluate_update, CompOp, Comparator, ParsedVersion, PreReleaseIdent, UpdateEvaluation,
    VersionReq,
};
