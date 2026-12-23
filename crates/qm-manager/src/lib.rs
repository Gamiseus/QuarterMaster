pub mod assets_ledger;
pub mod community;
pub mod conflict;
mod consumer;
pub mod devtools;
pub mod diagnostics_extra;
pub mod failure_groups;
pub mod fixes;
pub mod languages;
pub mod library;
pub mod line_rules;
mod pack_zip;
pub mod placement;
pub mod profiles;
pub mod region;
pub mod relocate;
mod resolution;
pub mod runs;
mod same_line;
pub mod save_cleanup;
pub mod save_fields;
pub mod semantic;
pub mod solver;
pub mod stacks;
pub mod storage;
pub mod suggestions;
pub mod syspath;
pub mod templates;
pub mod vanilla_assets;
pub mod winproc;

pub use conflict::{
    check_resolution, simulate_and_analyze_patches, simulate_and_analyze_patches_with,
    AttributedCodeLine, CompileCheck, ConflictResolutionSuggestion, DetectedConflict, EditCounts,
    ResolutionCheck, ResolutionImpact, RunsAsVerdict, SameLineDetail, SharedStack,
    SimulatedFileResult, SimulationOptions, SimulationReport, StackBlock,
};
pub use devtools::{
    check_pack_version, decode_profile_code, encode_profile_code, fold_requested_features,
    lint_mod_directory, package_mod_release, register_windows_protocols, requested_feature,
    scaffold_new_mod, ModLintReport, ModpackManifest, ModpackModEntry, PACK_FORMAT,
};
pub use library::{
    copy_directory_clean, extract_zip_safely, inspect_mod_directory, sha256_file,
    validate_safe_relative_path, ArchiveModCandidate, ImportSummary, InstalledMod, ModKind,
};
pub use profiles::{
    build_plan, build_plan_for, builtin_vanilla_profile, builtin_vanilla_slot,
    create_dir_junction_or_copy, is_game_running, is_reparse_point, remove_junction_or_dir,
    resolve_profile_order, ActivateError, ActivateExtras, Activation, ModProfile, ProfileDiff,
    ProfileSeparator, SaveBackupEntry, SaveCompatibilityReport, SaveProfile, SaveTags,
    KNOWN_NOTICES, NOTICE_LINE_RULES, NOTICE_STACKING, UNKNOWN_DLL_ERROR_PREFIX, VANILLA_ID,
};
#[cfg(any(test, feature = "test-seams"))]
pub use profiles::{corrupt_next_staged_plan, set_corrupt_plan_after_overlay};
pub use solver::{
    default_community_masterlist, resolve_load_order, CommunityRule, LoadOrderResolution,
    ResolvedModOrderEntry, SolverDiagnostic,
};
pub use storage::{
    detect_game_installation, detect_save_directory, detect_workspace_mods_dir,
    extract_game_version_from_main_lua, LaunchMethod, LauncherSettings, ModsSource,
    PendingTransaction, QuarterMasterPaths, StateJournal, VanillaGameInfo, WindowSettings,
};
