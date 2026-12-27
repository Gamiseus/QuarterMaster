//! Thin Tauri commands: each runs one `Service` call on the blocking pool.
use crate::plugins::{PluginPlace, Plugins};
use qm_core::handshake::{CrashReport, GluePatchEntry, StackMode};
use qm_core::patch::order::OrderRule;
use qm_core::patch::InsertPosition;
use qm_manager::languages::LanguageInfo;
use qm_manager::runs::LiveTest;
use qm_manager::storage::{DetectedPaths, ModsSource, WindowSettings};
use qm_manager::templates::TemplateInfo;
use qm_manager::{
    ArchiveModCandidate, ConflictResolutionSuggestion, LoadOrderResolution, ModProfile,
    ProfileDiff, SaveBackupEntry, SaveProfile, SharedStack,
};
use qm_schema::{ConfigValue, SaveComparison, SaveSummary};
use qm_service::dto::{
    IssueReportRequest, IssueReportResult, LegacyData, LegacyMoveResult, ManualImportResult,
    ManualInstall,
};
use qm_service::ops::crater::{CraterInfo, CraterSaveRequest, CraterSaved};
use qm_service::ops::debris::{DebrisInfo, DebrisSaveRequest, DebrisSaved};
use qm_service::ops::engine::{
    EngineCheck, EngineFile, EngineImport, EngineLibraryMod, EngineLint, EngineProjects,
    EngineSymbol, EngineTree, EngineWriteRequest,
};
use qm_service::ops::engine_test::{EngineTestPlan, LiveAnswer, LiveSent};
use qm_service::ops::extras::{FileView, LeftoverBackup, ModFileList};
use qm_service::ops::fields::FieldChange;
use qm_service::ops::game_values::GameThings;
use qm_service::ops::history::EngineVersion;
use qm_service::ops::languages::LanguageAdded;
use qm_service::ops::map_edit::{MapLibraryGroup, MapPieceChoice, MapTypeDoc, MapTypeSaved};
use qm_service::ops::map_preview::{MapGenerators, MapPreview, MapPreviewRequest};
use qm_service::ops::map_types::MapTypesView;
use qm_service::ops::modpacks::{ModpackPreview, ProfileCode};
use qm_service::ops::outline::{EngineOutline, EngineText, KeyStep, ThingKind};
use qm_service::ops::painters::{PaintKind, Painters};
use qm_service::ops::plugins::PluginInfo;
use qm_service::ops::release::UnnamedFile;
use qm_service::ops::release::{ReleaseChange, ReleaseInfo, ReleaseZip};
use qm_service::ops::rename::EngineRename;
use qm_service::ops::search::{EngineHits, EngineLine, EngineSearch};
use qm_service::ops::sounds::EngineSound;
use qm_service::ops::sprite_lineup::{
    SpriteCatalog, SpriteRef, SpriteSaveRequest, SpriteSaved, SpriteShelf, SpriteSource, SpriteUses,
};
use qm_service::ops::sprites::{RibbonInfo, SpriteKind};
use qm_service::ops::structures::{
    StructureOpened, StructureSaveRequest, StructureSaved, StructuresList,
};
use qm_service::ops::studio::{
    PatchDraft, StudioFileText, StudioGameFiles, StudioMatches, StudioPatchId, StudioPatchRef,
    StudioPatches, StudioPreview, StudioSaved,
};
use qm_service::ops::templates::{TemplateAddPreview, TemplateFileView};
use qm_service::ops::vehicle_edit::{VehicleEdits, VehicleSaved};
use qm_service::ops::vehicle_run::{TurretRun, TurretRunRequest};
use qm_service::ops::vehicle_view::{VehicleChoice, VehicleView};
use qm_service::ops::wreck::{WreckInfo, WreckSaveRequest, WreckSaved};
use qm_service::{
    AnchorCandidate, AppInfo, BisectPreview, BisectStatus, BisectView, CatalogQuery, CatalogResult,
    CompatChangesView, CompatExportPreview, CompatExportRequest, CompatExportResult,
    ConfigResetMode, ErrorKind, FileDiff, FixDraft, FixView, FixesView, GameStatus, HealthReport,
    ImportRequest, JobId, JobInfo, JournalUndoChoice, JournalUndoPreview, LaunchRequest,
    LoadOrderUpdate, Loadable, LogSource, ModDetail, ModPatchStatus, ModSummary, NewProfile,
    PatchDetail, PreviewChanges, PreviewResult, ProfileSettingsPatch, ProfileSummary, QmError,
    QmResult, RegionOptions, RegionRef, RevealKind, SaveSlotSummary, Service, SettingsPatch,
    SettingsView, SimulationOverview, StartupReport, SwitchPreview, TrialRequest, TrialResult,
    TrialSuspect, UndoPreview, UpdatesReport,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State};

const MSG_INTERNAL: &str = "Unexpected error. See the launcher log for details.";

/// Run `f` on the blocking pool; a panic becomes an `Internal` error.
async fn run<T: Send + 'static>(
    svc: &Service,
    f: impl FnOnce(&Service) -> QmResult<T> + Send + 'static,
) -> QmResult<T> {
    let svc = svc.clone();
    match tauri::async_runtime::spawn_blocking(move || f(&svc)).await {
        Ok(result) => result,
        Err(e) => {
            log::error!("command task failed: {e}");
            Err(QmError::new(ErrorKind::Internal, MSG_INTERNAL))
        }
    }
}

type Svc<'a> = State<'a, Service>;

// App

#[tauri::command]
#[specta::specta]
pub async fn app_info(svc: Svc<'_>) -> Result<AppInfo, QmError> {
    run(&svc, move |s| Ok(s.app_info())).await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_get(svc: Svc<'_>) -> Result<SettingsView, QmError> {
    run(&svc, move |s| Ok(s.settings_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_update(
    svc: Svc<'_>,
    startup: State<'_, Startup>,
    patch: SettingsPatch,
) -> Result<SettingsView, QmError> {
    update_and_rewatch(&svc, &startup, move |s| s.settings_update(patch)).await
}

#[tauri::command]
#[specta::specta]
pub async fn languages_list(svc: Svc<'_>) -> Result<Vec<LanguageInfo>, QmError> {
    run(&svc, move |s| Ok(s.languages_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn language_texts(svc: Svc<'_>, code: String) -> Result<Option<String>, QmError> {
    run(&svc, move |s| Ok(s.language_texts(&code))).await
}

#[tauri::command]
#[specta::specta]
pub async fn language_add(svc: Svc<'_>, path: PathBuf) -> Result<LanguageAdded, QmError> {
    run(&svc, move |s| s.language_add(&path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn language_install(svc: Svc<'_>, code: String) -> Result<LanguageInfo, QmError> {
    run(&svc, move |s| s.language_install(&code)).await
}

#[tauri::command]
#[specta::specta]
pub async fn language_remove(svc: Svc<'_>, code: String) -> Result<(), QmError> {
    run(&svc, move |s| s.language_remove(&code)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_overrides_move(svc: Svc<'_>) -> Result<String, QmError> {
    run(&svc, move |s| s.save_overrides_move()).await
}

/// The folders the file watcher reads from the settings only when it starts.
fn watched_folders(s: &Service) -> (Option<PathBuf>, Option<PathBuf>) {
    let st = s.paths().load_settings();
    (st.save_dir_path, st.workspace_mods_dir)
}

/// Runs the settings change `update`; when it moved the save or workspace folder, a new
/// watcher replaces the one startup made.
async fn update_and_rewatch(
    svc: &Service,
    startup: &Startup,
    update: impl FnOnce(&Service) -> QmResult<SettingsView> + Send + 'static,
) -> QmResult<SettingsView> {
    let (view, watch) = run(svc, move |s| {
        let before = watched_folders(s);
        let view = update(s)?;
        let watch = (watched_folders(s) != before).then(|| s.start_watching());
        Ok((view, watch))
    })
    .await?;
    match watch {
        Some(Ok(w)) => {
            let mut report = startup.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = report.as_mut() {
                r.watch = Some(w);
            }
        }
        Some(Err(e)) => log::warn!("file watching could not restart: {e}"),
        None => {}
    }
    Ok(view)
}

#[tauri::command]
#[specta::specta]
pub async fn paths_auto_detect(svc: Svc<'_>) -> Result<DetectedPaths, QmError> {
    run(&svc, move |s| Ok(s.paths_auto_detect())).await
}

#[tauri::command]
#[specta::specta]
pub async fn onboarding_complete(
    svc: Svc<'_>,
    startup: State<'_, Startup>,
    patch: SettingsPatch,
) -> Result<SettingsView, QmError> {
    update_and_rewatch(&svc, &startup, move |s| s.onboarding_complete(patch)).await
}

fn open_folder(path: &std::path::Path) -> Result<(), QmError> {
    std::process::Command::new(explorer_exe())
        .arg(path)
        .spawn()
        .map(drop)
        .map_err(|e| {
            QmError::new(ErrorKind::Io, "Could not open Explorer.").with_details(e.to_string())
        })
}

/// Opens a mod's folder in Explorer; the id is checked by the backend.
#[tauri::command]
#[specta::specta]
pub async fn mod_reveal(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| open_folder(&s.mod_folder(&id)?)).await
}

/// Open one of a fixed set of folders in Explorer.
#[tauri::command]
#[specta::specta]
pub async fn reveal(svc: Svc<'_>, kind: RevealKind) -> Result<(), QmError> {
    run(&svc, move |s| {
        let path = s.reveal_path(kind)?;
        open_folder(&path)
    })
    .await
}

/// The Windows open dialog over the window; the picked paths, empty when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn paths_pick(
    window: tauri::WebviewWindow,
    req: crate::shell::PickRequest,
) -> Result<Vec<String>, QmError> {
    let owner = owner_hwnd(&window);
    match tauri::async_runtime::spawn_blocking(move || crate::shell::pick(owner, req)).await {
        Ok(result) => result,
        Err(e) => {
            log::error!("file picker task failed: {e}");
            Err(QmError::new(ErrorKind::Internal, MSG_INTERNAL))
        }
    }
}

/// The window's raw handle for dialogs it owns; 0 (no owner) when it has none.
fn owner_hwnd(window: &tauri::WebviewWindow) -> isize {
    window.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

/// Opens an https link in the default browser; any other link is refused.
#[tauri::command]
#[specta::specta]
pub async fn url_open(url: String) -> Result<(), QmError> {
    match tauri::async_runtime::spawn_blocking(move || crate::shell::open_url(&url)).await {
        Ok(result) => result,
        Err(e) => {
            log::error!("open link task failed: {e}");
            Err(QmError::new(ErrorKind::Internal, MSG_INTERNAL))
        }
    }
}

/// What an install by hand left in the game folder, if anything.
#[tauri::command]
#[specta::specta]
pub async fn manual_install_check(svc: Svc<'_>) -> Result<Option<ManualInstall>, QmError> {
    run(&svc, move |s| Ok(s.manual_install_check())).await
}

#[tauri::command]
#[specta::specta]
pub async fn manual_install_import(svc: Svc<'_>) -> Result<ManualImportResult, QmError> {
    run(&svc, move |s| s.manual_install_import()).await
}

/// Data an earlier, not installed QuarterMaster left in `%APPDATA%`.
#[tauri::command]
#[specta::specta]
pub async fn legacy_data_check(svc: Svc<'_>) -> Result<Option<LegacyData>, QmError> {
    run(&svc, move |s| Ok(s.legacy_data_check())).await
}

#[tauri::command]
#[specta::specta]
pub async fn legacy_data_move(svc: Svc<'_>) -> Result<LegacyMoveResult, QmError> {
    run(&svc, move |s| s.legacy_data_move()).await
}

/// Close and start again; used after the data folder was replaced.
#[tauri::command]
#[specta::specta]
pub async fn app_restart(app: tauri::AppHandle) -> Result<(), QmError> {
    // The new launcher must not hand its arguments to this one.
    crate::links::closing();
    app.request_restart();
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn issue_report_build(
    svc: Svc<'_>,
    req: IssueReportRequest,
) -> Result<IssueReportResult, QmError> {
    run(&svc, move |s| s.issue_report_build(req)).await
}

/// `%SystemRoot%\explorer.exe` by absolute path, never a PATH or app-dir search.
fn explorer_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("explorer.exe")
}

/// Managed startup state; `None` until `Service::start` returns. Holds the file watcher alive.
#[derive(Default)]
pub struct Startup(pub Mutex<Option<StartupReport>>);

/// Shown when startup panicked, so the UI stops polling and points at the log.
pub const STARTUP_FAILED: &str = "Startup failed. See the launcher log.";

/// Runs `start`, turning a panic into a finished report that says startup failed.
pub fn run_startup(start: impl FnOnce() -> StartupReport) -> StartupReport {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(start)).unwrap_or_else(|_| {
        log::error!("startup panicked");
        StartupReport {
            recovered: Some(STARTUP_FAILED.to_string()),
            attached_pid: None,
            watch: None,
        }
    })
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct StartupStatus {
    pub done: bool,
    pub recovered: Option<String>,
    pub attached_pid: Option<u32>,
}

/// What Windows asked the launcher to open (`qm://` links, `.qmpack` files) since the last call.
#[tauri::command]
#[specta::specta]
pub async fn open_requests_take(
    pending: State<'_, crate::links::Pending>,
) -> Result<Vec<crate::links::OpenRequest>, QmError> {
    Ok(std::mem::take(
        &mut *pending.0.lock().unwrap_or_else(|e| e.into_inner()),
    ))
}

/// Shows QM Engine's window, with a mod in it when one is given.
#[tauri::command]
#[specta::specta]
pub async fn engine_window_open(
    app: tauri::AppHandle,
    what: Option<crate::windows::EngineOpen>,
) -> Result<(), QmError> {
    crate::windows::open_engine(&app, what)
        .map_err(|e| QmError::new(ErrorKind::Internal, e.to_string()))
}

/// What QM Engine was asked to show since the last call.
#[tauri::command]
#[specta::specta]
pub async fn engine_open_take(
    pending: State<'_, crate::windows::EnginePending>,
) -> Result<Option<crate::windows::EngineOpen>, QmError> {
    Ok(pending.0.lock().unwrap_or_else(|e| e.into_inner()).take())
}

/// QM Engine's plugins, and which of them this project uses.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugins(svc: Svc<'_>, folder: String) -> Result<Vec<PluginInfo>, QmError> {
    run(&svc, move |s| s.engine_plugins(&folder)).await
}

/// Turns a plugin on or off for a project.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_set(
    svc: Svc<'_>,
    folder: String,
    id: String,
    on: bool,
    everywhere: bool,
) -> Result<Vec<PluginInfo>, QmError> {
    run(&svc, move |s| {
        s.engine_plugin_set(&folder, &id, on, everywhere)
    })
    .await
}

/// Adds the plugin in a folder or a zip. Returns its id.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_add(
    svc: Svc<'_>,
    folder: String,
    path: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_plugin_add(&folder, &path)).await
}

/// Makes a plugin to start from. Returns its id.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_new(
    svc: Svc<'_>,
    folder: String,
    name: String,
    in_mod: bool,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_plugin_new(&folder, &name, in_mod)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_remove(
    app: tauri::AppHandle,
    svc: Svc<'_>,
    folder: String,
    id: String,
) -> Result<Vec<PluginInfo>, QmError> {
    run(&svc, move |s| {
        app.state::<Plugins>().stop(&id);
        s.engine_plugin_remove(&folder, &id)
    })
    .await
}

/// Opens a plugin's folder in Explorer, or the folder plugins are kept in.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_reveal(
    svc: Svc<'_>,
    folder: String,
    id: Option<String>,
) -> Result<(), QmError> {
    run(&svc, move |s| {
        open_folder(&s.engine_plugin_folder(&folder, id.as_deref())?)
    })
    .await
}

/// The programs there are for pictures and for drawings, and the ones that were picked.
#[tauri::command]
#[specta::specta]
pub async fn painters(svc: Svc<'_>) -> Result<Painters, QmError> {
    run(&svc, |s| Ok(s.painters())).await
}

/// Picks the program pictures or drawings open in; without a path the one Windows has.
#[tauri::command]
#[specta::specta]
pub async fn painter_set(
    svc: Svc<'_>,
    kind: PaintKind,
    path: Option<String>,
) -> Result<Painters, QmError> {
    run(&svc, move |s| s.painter_set(kind, path.as_deref())).await
}

/// Opens a picture or drawing of the open mod in the picked program, or a sound or text in the
/// program Windows has for it.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_file(svc: Svc<'_>, folder: String, path: String) -> Result<(), QmError> {
    run(&svc, move |s| {
        let file = s.engine_plugin_file(&folder, &path)?;
        match s.painter_for(&file) {
            Some(program) => crate::shell::open_file_in(program, file),
            None => crate::shell::open_file(file),
        }
    })
    .await
}

/// Has the open mod need another mod.
#[tauri::command]
#[specta::specta]
pub async fn engine_plugin_require(
    svc: Svc<'_>,
    folder: String,
    id: String,
    range: String,
) -> Result<(), QmError> {
    run(&svc, move |s| s.engine_plugin_require(&folder, &id, &range)).await
}

/// Starts a plugin for a project; `hello` is the first line it gets. Returns the number of this
/// start, which its `qm://plugin` events carry.
#[tauri::command]
#[specta::specta]
pub async fn plugin_start(
    app: tauri::AppHandle,
    svc: Svc<'_>,
    folder: String,
    id: String,
    hello: String,
) -> Result<u32, QmError> {
    run(&svc, move |s| {
        let with = s.engine_plugin_start(&folder, &id)?;
        app.state::<Plugins>().start(&app, &id, &with, &hello)
    })
    .await
}

/// One line of JSON to a running plugin.
#[tauri::command]
#[specta::specta]
pub async fn plugin_send(
    plugins: State<'_, Plugins>,
    id: String,
    line: String,
) -> Result<(), QmError> {
    plugins.say(&id, &line)
}

/// Puts a plugin's window at its place, or away.
#[tauri::command]
#[specta::specta]
pub async fn plugin_place(
    plugins: State<'_, Plugins>,
    id: String,
    place: Option<PluginPlace>,
) -> Result<(), QmError> {
    plugins.place(&id, place);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn plugin_stop(app: tauri::AppHandle, svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |_| {
        app.state::<Plugins>().stop(&id);
        Ok(())
    })
    .await
}

/// QM Engine's page was asked to close and shows its question about unsaved work.
#[tauri::command]
#[specta::specta]
pub async fn engine_close_heard(setup: State<'_, crate::windows::Setup>) -> Result<(), QmError> {
    setup.close_heard();
    Ok(())
}

/// Shows the launcher's window on one of its pages, for QM Engine.
#[tauri::command]
#[specta::specta]
pub async fn launcher_window_open(app: tauri::AppHandle, page: String) -> Result<(), QmError> {
    crate::links::queue(&app, vec![crate::links::OpenRequest::Page { page }]);
    Ok(())
}

/// Startup outcome, so the UI sees a recovery that ran before it listened for events.
#[tauri::command]
#[specta::specta]
pub async fn startup_status(startup: State<'_, Startup>) -> Result<StartupStatus, QmError> {
    let report = startup.0.lock().unwrap_or_else(|e| e.into_inner());
    Ok(match report.as_ref() {
        Some(r) => StartupStatus {
            done: true,
            recovered: r.recovered.clone(),
            attached_pid: r.attached_pid,
        },
        None => StartupStatus {
            done: false,
            recovered: None,
            attached_pid: None,
        },
    })
}

// Profiles

#[tauri::command]
#[specta::specta]
pub async fn profiles_list(svc: Svc<'_>) -> Result<Vec<ProfileSummary>, QmError> {
    run(&svc, move |s| Ok(s.profiles_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_get(svc: Svc<'_>, id: String) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_get(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_diff(svc: Svc<'_>, a: String, b: String) -> Result<ProfileDiff, QmError> {
    run(&svc, move |s| s.profile_diff(&a, &b)).await
}

/// Asks where to save the modpack with the native save dialog (the path never comes from the
/// UI), then writes it in a job. `None` when the dialog was cancelled. `all_files`: every
/// mod's files in the pack, also those Browse can download.
#[tauri::command]
#[specta::specta]
pub async fn modpack_export(
    window: tauri::WebviewWindow,
    svc: Svc<'_>,
    profile_id: String,
    all_files: bool,
) -> Result<Option<JobId>, QmError> {
    let name = svc.profile_get(&profile_id)?.name;
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let file_name = format!("{}.qmpack", safe.trim());
    let owner = owner_hwnd(&window);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::shell::save(owner, "QuarterMaster modpack", "qmpack", file_name)
    })
    .await
    .map_err(|_| QmError::new(ErrorKind::Internal, MSG_INTERNAL))??;
    let Some(dest) = picked else {
        return Ok(None);
    };
    run(&svc, move |s| {
        s.modpack_export(&profile_id, dest, all_files).map(Some)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn modpack_inspect(svc: Svc<'_>, path: PathBuf) -> Result<ModpackPreview, QmError> {
    run(&svc, move |s| s.modpack_inspect(&path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn modpack_import(
    svc: Svc<'_>,
    path: PathBuf,
    name: String,
    slot: Option<String>,
) -> Result<JobId, QmError> {
    run(&svc, move |s| s.modpack_import(path, name, slot)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_preview_switch(svc: Svc<'_>, id: String) -> Result<SwitchPreview, QmError> {
    run(&svc, move |s| s.profile_preview_switch(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_save_check(
    svc: Svc<'_>,
    id: String,
) -> Result<qm_manager::profiles::SaveCompatibilityReport, QmError> {
    run(&svc, move |s| s.profile_save_check(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_create(svc: Svc<'_>, req: NewProfile) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_create(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_rename(svc: Svc<'_>, id: String, name: String) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_rename(&id, &name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_update(
    svc: Svc<'_>,
    id: String,
    patch: ProfileSettingsPatch,
) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_update(&id, patch)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_delete(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.profile_delete(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_clone(
    svc: Svc<'_>,
    src_id: String,
    new_name: String,
) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_clone(&src_id, &new_name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_activate(svc: Svc<'_>, id: String) -> Result<ModProfile, QmError> {
    run(&svc, move |s| s.profile_activate(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn profile_export_code(svc: Svc<'_>, id: String) -> Result<ProfileCode, QmError> {
    run(&svc, move |s| s.profile_export_code(&id)).await
}

/// What a share code holds and where each mod would come from.
#[tauri::command]
#[specta::specta]
pub async fn profile_code_inspect(svc: Svc<'_>, code: String) -> Result<ModpackPreview, QmError> {
    run(&svc, move |s| s.profile_code_inspect(&code)).await
}

/// Downloads what a share code needs and makes its profile, in a job.
#[tauri::command]
#[specta::specta]
pub async fn profile_import_code(
    svc: Svc<'_>,
    code: String,
    name: String,
    slot: Option<String>,
) -> Result<JobId, QmError> {
    run(&svc, move |s| s.profile_import_code(&code, name, slot)).await
}

// Mods

#[tauri::command]
#[specta::specta]
pub async fn mods_list(svc: Svc<'_>) -> Result<Loadable<Vec<ModSummary>>, QmError> {
    run(&svc, move |s| Ok(s.mods_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_patches_get(
    svc: Svc<'_>,
    mod_id: String,
) -> Result<Loadable<Vec<ModPatchStatus>>, QmError> {
    run(&svc, move |s| s.mod_patches_get(&mod_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mods_patches_get(
    svc: Svc<'_>,
    ids: Vec<String>,
) -> Result<Loadable<HashMap<String, Vec<ModPatchStatus>>>, QmError> {
    run(&svc, move |s| Ok(s.mods_patches_get(&ids))).await
}

#[tauri::command]
#[specta::specta]
pub async fn compat_changes_get(
    svc: Svc<'_>,
    mod_id: String,
) -> Result<Loadable<CompatChangesView>, QmError> {
    run(&svc, move |s| s.compat_changes_get(&mod_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn compat_export_preview(
    svc: Svc<'_>,
    req: CompatExportRequest,
) -> Result<CompatExportPreview, QmError> {
    run(&svc, move |s| s.compat_export_preview(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn compat_export(
    svc: Svc<'_>,
    req: CompatExportRequest,
) -> Result<CompatExportResult, QmError> {
    run(&svc, move |s| s.compat_export(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_detail(svc: Svc<'_>, id: String) -> Result<ModDetail, QmError> {
    run(&svc, move |s| s.mod_detail(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mods_set_enabled(
    svc: Svc<'_>,
    ids: Vec<String>,
    enabled: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| s.mods_set_enabled(&ids, enabled)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_config_set(
    svc: Svc<'_>,
    id: String,
    values: HashMap<String, ConfigValue>,
) -> Result<HashMap<String, ConfigValue>, QmError> {
    run(&svc, move |s| s.mod_config_set(&id, values)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_config_reset(
    svc: Svc<'_>,
    id: String,
    mode: ConfigResetMode,
) -> Result<HashMap<String, ConfigValue>, QmError> {
    run(&svc, move |s| s.mod_config_reset(&id, mode)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_import_inspect(
    svc: Svc<'_>,
    path: PathBuf,
    allow_unmanaged: bool,
) -> Result<Vec<ArchiveModCandidate>, QmError> {
    run(&svc, move |s| s.mod_import_inspect(&path, allow_unmanaged)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_import(svc: Svc<'_>, req: ImportRequest) -> Result<JobId, QmError> {
    run(&svc, move |s| s.mod_import(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_uninstall(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.mod_uninstall(&id)).await
}

// Load order

#[tauri::command]
#[specta::specta]
pub async fn load_order_get(svc: Svc<'_>) -> Result<Loadable<LoadOrderResolution>, QmError> {
    run(&svc, move |s| Ok(s.load_order_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn simulation_get(svc: Svc<'_>) -> Result<Loadable<SimulationOverview>, QmError> {
    run(&svc, move |s| Ok(s.simulation_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn file_diff_get(
    svc: Svc<'_>,
    target_file: String,
) -> Result<Loadable<FileDiff>, QmError> {
    run(&svc, move |s| s.file_diff_get(&target_file)).await
}

#[tauri::command]
#[specta::specta]
pub async fn load_order_set(
    svc: Svc<'_>,
    update: LoadOrderUpdate,
) -> Result<LoadOrderResolution, QmError> {
    run(&svc, move |s| s.load_order_set(update)).await
}

#[tauri::command]
#[specta::specta]
pub async fn patch_set_enabled(
    svc: Svc<'_>,
    patch_id: String,
    enabled: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| s.patch_set_enabled(&patch_id, enabled)).await
}

#[tauri::command]
#[specta::specta]
pub async fn conflict_resolve(
    svc: Svc<'_>,
    suggestion: ConflictResolutionSuggestion,
    winner_index: Option<u32>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.conflict_resolve(suggestion, winner_index)).await
}

// Patch tools (plan 2d)

#[tauri::command]
#[specta::specta]
pub async fn patch_detail(svc: Svc<'_>, patch_id: String) -> Result<PatchDetail, QmError> {
    run(&svc, move |s| s.patch_detail(&patch_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn simulation_preview(
    svc: Svc<'_>,
    changes: PreviewChanges,
) -> Result<PreviewResult, QmError> {
    run(&svc, move |s| s.simulation_preview(changes)).await
}

#[tauri::command]
#[specta::specta]
pub async fn trial_preview(
    svc: Svc<'_>,
    changes: qm_manager::runs::TrialChanges,
) -> Result<PreviewResult, QmError> {
    run(&svc, move |s| s.trial_preview(changes)).await
}

#[tauri::command]
#[specta::specta]
pub async fn anchor_candidates(
    svc: Svc<'_>,
    target_file: String,
    line: u32,
    radius: u32,
    region: Option<RegionRef>,
) -> Result<Vec<AnchorCandidate>, QmError> {
    run(&svc, move |s| {
        s.anchor_candidates(&target_file, line, radius, region)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn region_options(
    svc: Svc<'_>,
    target_file: String,
    patch_id: String,
    conflict_id: Option<String>,
) -> Result<RegionOptions, QmError> {
    run(&svc, move |s| {
        s.region_options(&target_file, &patch_id, conflict_id.as_deref())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn glue_patch_create(
    svc: Svc<'_>,
    base_patch_id: String,
    pattern: String,
    position: InsertPosition,
    conflict_id: Option<String>,
) -> Result<GluePatchEntry, QmError> {
    run(&svc, move |s| {
        s.glue_patch_create_for(&base_patch_id, &pattern, position, conflict_id.as_deref())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn glue_patch_remove(svc: Svc<'_>, glue_id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.glue_patch_remove(&glue_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn patch_order_set(svc: Svc<'_>, rule: OrderRule) -> Result<(), QmError> {
    run(&svc, move |s| s.patch_order_set(rule)).await
}

#[tauri::command]
#[specta::specta]
pub async fn patch_order_reset(svc: Svc<'_>, patch_id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.patch_order_reset(&patch_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn stacks_get(
    svc: Svc<'_>,
    target_file: Option<String>,
) -> Result<Vec<SharedStack>, QmError> {
    run(&svc, move |s| s.stacks_get(target_file.as_deref())).await
}

#[tauri::command]
#[specta::specta]
pub async fn stacking_set(svc: Svc<'_>, mode: StackMode) -> Result<(), QmError> {
    run(&svc, move |s| s.stacking_set(mode)).await
}

#[tauri::command]
#[specta::specta]
pub async fn line_rules_set(svc: Svc<'_>, on: bool) -> Result<(), QmError> {
    run(&svc, move |s| s.line_rules_set(on)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notice_dismiss(svc: Svc<'_>, key: String) -> Result<(), QmError> {
    run(&svc, move |s| s.notice_dismiss(&key)).await
}

// Fixes (Phase C)

#[tauri::command]
#[specta::specta]
pub async fn fixes_list(svc: Svc<'_>) -> Result<FixesView, QmError> {
    run(&svc, move |s| s.fixes_list()).await
}

#[tauri::command]
#[specta::specta]
pub async fn fixes_import(svc: Svc<'_>) -> Result<FixesView, QmError> {
    run(&svc, move |s| s.fixes_import()).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_create(svc: Svc<'_>, draft: FixDraft) -> Result<FixView, QmError> {
    run(&svc, move |s| s.fix_create(draft)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_create_many(svc: Svc<'_>, drafts: Vec<FixDraft>) -> Result<Vec<FixView>, QmError> {
    run(&svc, move |s| s.fix_create_many(drafts)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_suggestion_apply(
    svc: Svc<'_>,
    drafts: Vec<FixDraft>,
    removes: Vec<String>,
) -> Result<Vec<FixView>, QmError> {
    run(&svc, move |s| s.fix_suggestion_apply(drafts, removes)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_undo_preview(svc: Svc<'_>, fix_id: String) -> Result<UndoPreview, QmError> {
    run(&svc, move |s| s.fix_undo_preview(&fix_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_undo(svc: Svc<'_>, fix_id: String, confirmed: bool) -> Result<(), QmError> {
    run(&svc, move |s| s.fix_undo(&fix_id, confirmed)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_journal_undo_preview(
    svc: Svc<'_>,
    entry_index: u32,
) -> Result<JournalUndoPreview, QmError> {
    run(&svc, move |s| s.fix_journal_undo_preview(entry_index)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_journal_undo(
    svc: Svc<'_>,
    entry_index: u32,
    choice: Option<JournalUndoChoice>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.fix_journal_undo(entry_index, choice)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_set_paused(
    svc: Svc<'_>,
    fix_id: String,
    paused: bool,
) -> Result<FixView, QmError> {
    run(&svc, move |s| s.fix_set_paused(&fix_id, paused)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_accept(svc: Svc<'_>, fix_id: String) -> Result<FixView, QmError> {
    run(&svc, move |s| s.fix_accept(&fix_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn fix_rebind(
    svc: Svc<'_>,
    fix_id: String,
    patch_id: String,
) -> Result<FixView, QmError> {
    run(&svc, move |s| s.fix_rebind(&fix_id, &patch_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn patch_set_enabled_many(
    svc: Svc<'_>,
    patch_ids: Vec<String>,
    enabled: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| s.patch_set_enabled_many(&patch_ids, enabled)).await
}

// Saves

#[tauri::command]
#[specta::specta]
pub async fn saves_list(svc: Svc<'_>) -> Result<Vec<SaveSlotSummary>, QmError> {
    run(&svc, move |s| Ok(s.saves_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_detail(svc: Svc<'_>, id: String) -> Result<SaveSummary, QmError> {
    run(&svc, move |s| s.save_detail(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn saves_compare(svc: Svc<'_>, a: String, b: String) -> Result<SaveComparison, QmError> {
    run(&svc, move |s| s.saves_compare(&a, &b)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_activate(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.save_activate(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_clone(
    svc: Svc<'_>,
    src_id: String,
    new_id: String,
    new_name: String,
) -> Result<SaveProfile, QmError> {
    run(&svc, move |s| s.save_clone(&src_id, &new_id, &new_name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_backup(
    svc: Svc<'_>,
    id: String,
    label: String,
) -> Result<SaveBackupEntry, QmError> {
    run(&svc, move |s| s.save_backup(&id, &label)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_restore(svc: Svc<'_>, id: String, backup_id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.save_restore(&id, &backup_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_put_back_offer(
    svc: Svc<'_>,
) -> Result<Option<qm_service::ops::saves::SavePutBackOffer>, QmError> {
    run(&svc, |s| Ok(s.save_put_back_offer())).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_put_back_answer(
    svc: Svc<'_>,
    offer: qm_service::ops::saves::SavePutBackOffer,
    put_back: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| s.save_put_back_answer(&offer, put_back)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_delete_backup(
    svc: Svc<'_>,
    id: String,
    backup_id: String,
) -> Result<(), QmError> {
    run(&svc, move |s| s.save_delete_backup(&id, &backup_id)).await
}

// Launch

#[tauri::command]
#[specta::specta]
pub async fn game_status(svc: Svc<'_>) -> Result<GameStatus, QmError> {
    run(&svc, move |s| Ok(s.game_status())).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_launch(svc: Svc<'_>, req: LaunchRequest) -> Result<GameStatus, QmError> {
    run(&svc, move |s| s.game_launch(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_launch_trial(svc: Svc<'_>, req: TrialRequest) -> Result<GameStatus, QmError> {
    run(&svc, move |s| s.game_launch_trial(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn diagnostic_run_preview(
    svc: Svc<'_>,
) -> Result<qm_service::DiagnosticRunPreview, QmError> {
    run(&svc, move |s| Ok(s.diagnostic_run_preview())).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_launch_diagnostic(
    svc: Svc<'_>,
    req: qm_service::DiagnosticRunRequest,
) -> Result<GameStatus, QmError> {
    run(&svc, move |s| s.game_launch_diagnostic(req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn diagnostic_run_result(
    svc: Svc<'_>,
) -> Result<Option<qm_service::DiagnosticRunResult>, QmError> {
    run(&svc, move |s| Ok(s.diagnostic_run_result())).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_start(svc: Svc<'_>, run_id: String) -> Result<BisectView, QmError> {
    run(&svc, move |s| s.bisect_start(&run_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_get(svc: Svc<'_>) -> Result<BisectStatus, QmError> {
    run(&svc, move |s| Ok(s.bisect_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_preview(svc: Svc<'_>) -> Result<BisectPreview, QmError> {
    run(&svc, move |s| s.bisect_preview()).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_launch(
    svc: Svc<'_>,
    method: Option<qm_manager::LaunchMethod>,
) -> Result<GameStatus, QmError> {
    run(&svc, move |s| s.bisect_launch(method)).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_answer(svc: Svc<'_>, result: TrialResult) -> Result<BisectView, QmError> {
    run(&svc, move |s| s.bisect_answer(result)).await
}

#[tauri::command]
#[specta::specta]
pub async fn bisect_stop(svc: Svc<'_>) -> Result<BisectView, QmError> {
    run(&svc, move |s| s.bisect_stop()).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_restore_clean(svc: Svc<'_>) -> Result<(), QmError> {
    run(&svc, move |s| s.game_restore_clean()).await
}

// Diagnostics

#[tauri::command]
#[specta::specta]
pub async fn health_get(svc: Svc<'_>) -> Result<Loadable<HealthReport>, QmError> {
    run(&svc, move |s| Ok(s.health_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn crashes_list(svc: Svc<'_>) -> Result<Vec<CrashReport>, QmError> {
    run(&svc, move |s| Ok(s.crashes_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn runs_list(
    svc: Svc<'_>,
    profile_id: String,
) -> Result<Vec<qm_manager::runs::RunEntry>, QmError> {
    run(&svc, move |s| s.runs_list(&profile_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn assets_ledger(
    svc: Svc<'_>,
) -> Result<Loadable<qm_manager::assets_ledger::AssetLedger>, QmError> {
    run(&svc, |s| s.assets_ledger()).await
}

#[tauri::command]
#[specta::specta]
pub async fn asset_choice_preview(
    svc: Svc<'_>,
    key: String,
    winner: String,
) -> Result<qm_service::ops::assets::AssetChoicePreview, QmError> {
    run(&svc, move |s| s.asset_choice_preview(&key, &winner)).await
}

#[tauri::command]
#[specta::specta]
pub async fn asset_choice_clear(svc: Svc<'_>, key: String) -> Result<(), QmError> {
    run(&svc, move |s| s.asset_choice_clear(&key)).await
}

#[tauri::command]
#[specta::specta]
pub async fn faction_choices(
    svc: Svc<'_>,
) -> Result<Loadable<Vec<qm_service::ops::assets::FactionSideChoice>>, QmError> {
    run(&svc, |s| s.faction_choices()).await
}

#[tauri::command]
#[specta::specta]
pub async fn faction_pick_set(
    svc: Svc<'_>,
    side: String,
    faction_id: Option<String>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.faction_pick_set(&side, faction_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn logs_tail(
    svc: Svc<'_>,
    source: LogSource,
    lines: u32,
) -> Result<Vec<String>, QmError> {
    run(&svc, move |s| s.logs_tail(source, lines)).await
}

#[tauri::command]
#[specta::specta]
pub async fn diagnostic_bundle_build(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| s.diagnostic_bundle_build()).await
}

#[tauri::command]
#[specta::specta]
pub async fn crash_disable_suspect(svc: Svc<'_>, crash_id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.crash_disable_suspect(&crash_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn crash_suspect(
    svc: Svc<'_>,
    crash_id: String,
) -> Result<Option<TrialSuspect>, QmError> {
    run(&svc, move |s| s.crash_suspect(&crash_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn dll_repair(svc: Svc<'_>) -> Result<String, QmError> {
    run(&svc, move |s| s.dll_repair()).await
}

#[tauri::command]
#[specta::specta]
pub async fn overwrite_clear(svc: Svc<'_>) -> Result<u32, QmError> {
    run(&svc, move |s| s.overwrite_clear()).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_update_acknowledge(svc: Svc<'_>) -> Result<(), QmError> {
    run(&svc, move |s| s.game_update_acknowledge()).await
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_sync(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| s.workspace_sync()).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_rename(svc: Svc<'_>, id: String, name: String) -> Result<SaveProfile, QmError> {
    run(&svc, move |s| s.save_rename(&id, &name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_create(svc: Svc<'_>, name: String) -> Result<SaveProfile, QmError> {
    run(&svc, move |s| s.save_create(&name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_delete(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.save_delete(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_cleanup(
    svc: Svc<'_>,
    id: String,
    fields: Vec<String>,
) -> Result<qm_manager::save_cleanup::SaveCleanup, QmError> {
    run(&svc, move |s| s.save_cleanup(&id, &fields)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_remove_mod_data(
    svc: Svc<'_>,
    id: String,
    mod_id: String,
) -> Result<qm_manager::save_cleanup::SaveCleanup, QmError> {
    run(&svc, move |s| s.save_remove_mod_data(&id, &mod_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_reset(svc: Svc<'_>, id: String) -> Result<(), QmError> {
    run(&svc, move |s| s.save_reset(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn save_lock_set(svc: Svc<'_>, id: String, locked: bool) -> Result<SaveProfile, QmError> {
    run(&svc, move |s| s.save_lock_set(&id, locked)).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_sprite_get(svc: Svc<'_>, kind: SpriteKind, id: u32) -> Result<String, QmError> {
    run(&svc, move |s| s.game_sprite_get(kind, id)).await
}

/// Largest dossier text accepted for export.
const MAX_DOSSIER_BYTES: usize = 1024 * 1024;

/// Asks where to save a slot's dossier with the native save dialog, then writes `text` there.
/// The path comes only from that dialog, never from the UI. Returns the file name, or `None`
/// when the dialog was cancelled.
#[tauri::command]
#[specta::specta]
pub async fn save_dossier_export(
    window: tauri::WebviewWindow,
    slot_name: String,
    text: String,
) -> Result<Option<String>, QmError> {
    if text.len() > MAX_DOSSIER_BYTES {
        return Err(QmError::new(
            ErrorKind::InvalidInput,
            "The dossier is too large to export.",
        ));
    }
    let safe: String = slot_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let file_name = format!("{} dossier.txt", safe.trim());
    let owner = owner_hwnd(&window);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::shell::save(owner, "Text", "txt", file_name)
    })
    .await
    .map_err(|_| QmError::new(ErrorKind::Internal, MSG_INTERNAL))??;
    let Some(path) = picked else {
        return Ok(None);
    };
    std::fs::write(&path, text.as_bytes()).map_err(|e| {
        QmError::new(ErrorKind::Io, "The dossier could not be saved.").with_details(e.to_string())
    })?;
    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()))
}

#[tauri::command]
#[specta::specta]
pub async fn game_ribbons_get(svc: Svc<'_>) -> Result<Vec<RibbonInfo>, QmError> {
    run(&svc, move |s| s.game_ribbons_get()).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_auto_update_set(
    svc: Svc<'_>,
    mod_id: String,
    enabled: Option<bool>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.mod_auto_update_set(&mod_id, enabled)).await
}

// Updates and catalog

#[tauri::command]
#[specta::specta]
pub async fn updates_get(svc: Svc<'_>) -> Result<Loadable<UpdatesReport>, QmError> {
    run(&svc, move |s| Ok(s.updates_get())).await
}

#[tauri::command]
#[specta::specta]
pub async fn updates_refresh(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| Ok(s.updates_refresh())).await
}

#[tauri::command]
#[specta::specta]
pub async fn catalog_get(
    svc: Svc<'_>,
    query: CatalogQuery,
) -> Result<Loadable<CatalogResult>, QmError> {
    run(&svc, move |s| Ok(s.catalog_get(query))).await
}

#[tauri::command]
#[specta::specta]
pub async fn catalog_refresh(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| Ok(s.catalog_refresh())).await
}

#[tauri::command]
#[specta::specta]
pub async fn catalog_install(
    svc: Svc<'_>,
    download_url: String,
    mod_id: Option<String>,
) -> Result<JobId, QmError> {
    run(&svc, move |s| s.catalog_install(&download_url, mod_id)).await
}

/// One of a catalog mod's other versions, beside the one installed, for the active profile.
#[tauri::command]
#[specta::specta]
pub async fn catalog_install_version(svc: Svc<'_>, download_url: String) -> Result<JobId, QmError> {
    run(&svc, move |s| s.catalog_install_version(&download_url)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_update_install(svc: Svc<'_>, mod_id: String) -> Result<JobId, QmError> {
    run(&svc, move |s| s.mod_update_install(&mod_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn launcher_update_install(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| s.launcher_update_install()).await
}

#[tauri::command]
#[specta::specta]
pub async fn launcher_update_apply(svc: Svc<'_>) -> Result<(), QmError> {
    run(&svc, move |s| s.launcher_update_apply()).await
}

#[tauri::command]
#[specta::specta]
pub async fn launcher_update_rollback(svc: Svc<'_>) -> Result<(), QmError> {
    run(&svc, move |s| s.launcher_update_rollback()).await
}

// Jobs

#[tauri::command]
#[specta::specta]
pub async fn jobs_list(svc: Svc<'_>) -> Result<Vec<JobInfo>, QmError> {
    run(&svc, move |s| Ok(s.jobs().list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn job_cancel(svc: Svc<'_>, id: JobId) -> Result<(), QmError> {
    run(&svc, move |s| s.jobs().cancel(id)).await
}

// Mod colours, the game window, the mods source, stored copies, file previews

#[tauri::command]
#[specta::specta]
pub async fn mod_color_set(
    svc: Svc<'_>,
    mod_id: String,
    color: Option<u8>,
) -> Result<SettingsView, QmError> {
    run(&svc, move |s| s.mod_color_set(&mod_id, color)).await
}

#[tauri::command]
#[specta::specta]
pub async fn window_settings_set(
    svc: Svc<'_>,
    window: WindowSettings,
) -> Result<SettingsView, QmError> {
    run(&svc, move |s| s.window_settings_set(window)).await
}

/// Stores the mods source, and the profile picked there, and starts the launcher again, so it
/// opens on the other set of mods and profiles.
#[tauri::command]
#[specta::specta]
pub async fn mods_source_set(
    app: tauri::AppHandle,
    svc: Svc<'_>,
    source: ModsSource,
    profile: Option<String>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.mods_source_set(source, profile.as_deref())).await?;
    app.restart()
}

/// The profiles of the set of mods that is not in use.
#[tauri::command]
#[specta::specta]
pub async fn profiles_other(svc: Svc<'_>) -> Result<Vec<ProfileSummary>, QmError> {
    run(&svc, move |s| Ok(s.profiles_other())).await
}

#[tauri::command]
#[specta::specta]
pub async fn leftover_backups_list(svc: Svc<'_>) -> Result<Vec<LeftoverBackup>, QmError> {
    run(&svc, move |s| Ok(s.leftover_backups_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn leftover_backup_delete(svc: Svc<'_>, name: String) -> Result<(), QmError> {
    run(&svc, move |s| s.leftover_backup_delete(&name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn game_dump_full(svc: Svc<'_>) -> Result<JobId, QmError> {
    run(&svc, move |s| s.game_dump_full()).await
}

#[tauri::command]
#[specta::specta]
pub async fn file_view(svc: Svc<'_>, source: String, path: String) -> Result<FileView, QmError> {
    run(&svc, move |s| s.file_view(&source, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_readme_image(
    svc: Svc<'_>,
    id: String,
    path: String,
) -> Result<Option<String>, QmError> {
    run(&svc, move |s| s.mod_readme_image(&id, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_version_remove(svc: Svc<'_>, id: String, version: String) -> Result<(), QmError> {
    run(&svc, move |s| s.mod_version_remove(&id, &version)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_files(svc: Svc<'_>, id: String) -> Result<ModFileList, QmError> {
    run(&svc, move |s| s.mod_files(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn conflict_dismiss(
    svc: Svc<'_>,
    conflict_id: String,
    dismissed: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| s.conflict_dismiss(&conflict_id, dismissed)).await
}

#[tauri::command]
#[specta::specta]
pub async fn mod_version_set(
    svc: Svc<'_>,
    id: String,
    version: Option<String>,
) -> Result<ModSummary, QmError> {
    run(&svc, move |s| s.mod_version_set(&id, version)).await
}

// QM Engine (sub-project 3)

#[tauri::command]
#[specta::specta]
pub async fn engine_projects(svc: Svc<'_>) -> Result<EngineProjects, QmError> {
    run(&svc, move |s| s.engine_projects()).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_library_mods(svc: Svc<'_>) -> Result<Vec<EngineLibraryMod>, QmError> {
    run(&svc, move |s| Ok(s.engine_library_mods())).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_tree(svc: Svc<'_>, folder: String) -> Result<EngineTree, QmError> {
    run(&svc, move |s| s.engine_tree(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_file_read(
    svc: Svc<'_>,
    folder: String,
    path: String,
) -> Result<EngineFile, QmError> {
    run(&svc, move |s| s.engine_file_read(&folder, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_file_write(
    svc: Svc<'_>,
    folder: String,
    req: EngineWriteRequest,
) -> Result<EngineFile, QmError> {
    run(&svc, move |s| s.engine_file_write(&folder, req)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_file_create(
    svc: Svc<'_>,
    folder: String,
    path: String,
    is_folder: bool,
) -> Result<(), QmError> {
    run(&svc, move |s| {
        s.engine_file_create(&folder, &path, is_folder)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_files_import(
    svc: Svc<'_>,
    folder: String,
    into: String,
    files: Vec<EngineImport>,
) -> Result<Vec<String>, QmError> {
    run(&svc, move |s| s.engine_files_import(&folder, &into, &files)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_sound(svc: Svc<'_>, folder: String, name: String) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_sound(&folder, &name)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_file_rename(
    svc: Svc<'_>,
    folder: String,
    from: String,
    to: String,
) -> Result<(), QmError> {
    run(&svc, move |s| s.engine_file_rename(&folder, &from, &to)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_file_delete(svc: Svc<'_>, folder: String, path: String) -> Result<(), QmError> {
    run(&svc, move |s| s.engine_file_delete(&folder, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_check(
    svc: Svc<'_>,
    folder: String,
    path: String,
    text: String,
) -> Result<EngineCheck, QmError> {
    run(&svc, move |s| s.engine_check(&folder, &path, &text)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_lint(svc: Svc<'_>, folder: String) -> Result<EngineLint, QmError> {
    run(&svc, move |s| s.engine_lint(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_symbols(svc: Svc<'_>) -> Result<Vec<EngineSymbol>, QmError> {
    run(&svc, move |s| Ok(s.engine_symbols().as_ref().clone())).await
}

/// QuarterMaster's Lua functions, with what they do.
#[tauri::command]
#[specta::specta]
pub async fn engine_api() -> Result<Vec<qm_core::api::ApiFunction>, QmError> {
    Ok(qm_core::api::functions().to_vec())
}

#[tauri::command]
#[specta::specta]
pub async fn engine_outline(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
) -> Result<EngineOutline, QmError> {
    run(&svc, move |s| s.engine_outline(&folder, &unsaved)).await
}

/// The game's sounds, with what the mod plays in their place.
#[tauri::command]
#[specta::specta]
pub async fn engine_sounds(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
) -> Result<Vec<EngineSound>, QmError> {
    run(&svc, move |s| s.engine_sounds(&folder, &unsaved)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_rename_thing(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
    kind: ThingKind,
    id: String,
    to: String,
) -> Result<EngineRename, QmError> {
    run(&svc, move |s| {
        s.engine_rename_thing(&folder, &unsaved, kind, &id, &to)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_rename_path(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
    from: String,
    to: String,
) -> Result<Vec<EngineText>, QmError> {
    run(&svc, move |s| {
        s.engine_rename_path(&folder, &unsaved, &from, &to)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_search(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
    ask: EngineSearch,
) -> Result<EngineHits, QmError> {
    run(&svc, move |s| s.engine_search(&folder, &unsaved, &ask)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_replace(
    svc: Svc<'_>,
    folder: String,
    unsaved: Vec<EngineText>,
    ask: EngineSearch,
    to: String,
    only: Option<EngineLine>,
) -> Result<Vec<EngineText>, QmError> {
    run(&svc, move |s| {
        s.engine_replace(&folder, &unsaved, &ask, &to, only.as_ref())
    })
    .await
}

/// What a file of the mod was before QM Engine wrote it, the newest first.
#[tauri::command]
#[specta::specta]
pub async fn engine_versions(
    svc: Svc<'_>,
    folder: String,
    path: String,
) -> Result<Vec<EngineVersion>, QmError> {
    run(&svc, move |s| s.engine_versions(&folder, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_version(
    svc: Svc<'_>,
    folder: String,
    path: String,
    id: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_version(&folder, &path, &id)).await
}

/// Copies a file of the mod beside itself; gives the copy's path.
#[tauri::command]
#[specta::specta]
pub async fn engine_file_duplicate(
    svc: Svc<'_>,
    folder: String,
    path: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_file_duplicate(&folder, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_add_features(
    svc: Svc<'_>,
    folder: String,
    features: Vec<String>,
) -> Result<bool, QmError> {
    run(&svc, move |s| s.engine_add_features(&folder, &features)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_game_things(svc: Svc<'_>, kind: ThingKind) -> Result<GameThings, QmError> {
    run(&svc, move |s| {
        Ok(s.engine_game_things(kind).as_ref().clone())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_field_values(
    svc: Svc<'_>,
    text: String,
    key: Vec<KeyStep>,
) -> Result<serde_json::Value, QmError> {
    run(&svc, move |s| s.engine_field_values(&text, &key)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_field_line(
    svc: Svc<'_>,
    text: String,
    key: Vec<KeyStep>,
) -> Result<Option<u32>, QmError> {
    run(&svc, move |s| Ok(s.engine_field_line(&text, &key))).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_field_edits(
    svc: Svc<'_>,
    text: String,
    changes: Vec<FieldChange>,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_field_edits(&text, &changes)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_copy_to_workspace(
    svc: Svc<'_>,
    mod_id: String,
    version: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_copy_to_workspace(&mod_id, &version)).await
}

// ---- Map types (QM Engine) ----

#[tauri::command]
#[specta::specta]
pub async fn engine_map_types(
    svc: Svc<'_>,
    folder: String,
    seed: i64,
) -> Result<MapTypesView, QmError> {
    run(&svc, move |s| s.engine_map_types(&folder, seed)).await
}

/// What the map preview can build: the game's builders and the mod's map types.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_generators(svc: Svc<'_>, folder: String) -> Result<MapGenerators, QmError> {
    run(&svc, move |s| s.engine_map_generators(&folder)).await
}

/// A whole battle map, built and drawn by the game's own code with the mod on.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_preview(
    svc: Svc<'_>,
    folder: String,
    req: MapPreviewRequest,
) -> Result<MapPreview, QmError> {
    run(&svc, move |s| s.engine_map_preview(&folder, req)).await
}

// ---- Map editor (QM Engine) ----

/// A map type of the mod's qm.toml, as the map editor holds it (JSON).
#[tauri::command]
#[specta::specta]
pub async fn engine_map_type_get(
    svc: Svc<'_>,
    folder: String,
    key: String,
) -> Result<MapTypeDoc, QmError> {
    run(&svc, move |s| s.engine_map_type_get(&folder, &key)).await
}

/// Writes a map type into the mod's qm.toml, after the check; keys left as they were keep
/// their comments.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_type_save(
    svc: Svc<'_>,
    folder: String,
    key: String,
    json: String,
    fight_on: bool,
) -> Result<MapTypeSaved, QmError> {
    run(&svc, move |s| {
        s.engine_map_type_save(&folder, &key, &json, fight_on)
    })
    .await
}

/// Takes a map type out of the mod's qm.toml and its [map] types.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_type_delete(
    svc: Svc<'_>,
    folder: String,
    key: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_map_type_delete(&folder, &key)).await
}

/// The pieces a map group member can be: the game's objects, trees and rocks, the mod's images.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_catalogue(
    svc: Svc<'_>,
    folder: String,
) -> Result<Vec<MapPieceChoice>, QmError> {
    run(&svc, move |s| s.engine_map_catalogue(&folder)).await
}

/// The library of saved map groups.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_library(svc: Svc<'_>) -> Result<Vec<MapLibraryGroup>, QmError> {
    run(&svc, move |s| s.engine_map_library()).await
}

/// Saves a group to the library, with copies of the mod's images it names.
#[tauri::command]
#[specta::specta]
pub async fn engine_map_library_save(
    svc: Svc<'_>,
    folder: String,
    name: String,
    json: String,
) -> Result<String, QmError> {
    run(&svc, move |s| {
        s.engine_map_library_save(&folder, &name, &json)
    })
    .await
}

/// A saved group for the mod: its images copied into the mod, the group naming them (JSON).
#[tauri::command]
#[specta::specta]
pub async fn engine_map_library_take(
    svc: Svc<'_>,
    folder: String,
    name: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_map_library_take(&folder, &name)).await
}

// ---- Sprite line-up (QM Engine) ----

#[tauri::command]
#[specta::specta]
pub async fn engine_sprite_shelves(
    svc: Svc<'_>,
    folder: String,
) -> Result<Vec<SpriteShelf>, QmError> {
    run(&svc, move |s| s.engine_sprite_shelves(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_sprite_catalog(
    svc: Svc<'_>,
    source: SpriteSource,
    owner: String,
) -> Result<SpriteCatalog, QmError> {
    run(&svc, move |s| s.engine_sprite_catalog(source, &owner)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_sprite_image(svc: Svc<'_>, sprite: SpriteRef) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_sprite_image(&sprite)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_sprite_uses(
    svc: Svc<'_>,
    folder: String,
    path: String,
) -> Result<SpriteUses, QmError> {
    run(&svc, move |s| s.engine_sprite_uses(&folder, &path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_sprite_save(
    svc: Svc<'_>,
    folder: String,
    req: SpriteSaveRequest,
) -> Result<SpriteSaved, QmError> {
    run(&svc, move |s| s.engine_sprite_save(&folder, req)).await
}

// ---- Structures (QM Engine) ----

/// The profiles of a workspace mod's structures.toml, and the game's buildings.
#[tauri::command]
#[specta::specta]
pub async fn engine_structures(svc: Svc<'_>, folder: String) -> Result<StructuresList, QmError> {
    run(&svc, move |s| s.engine_structures(&folder)).await
}

/// The profile key of an image.
#[tauri::command]
#[specta::specta]
pub async fn engine_structure_key(
    svc: Svc<'_>,
    folder: String,
    sprite: SpriteRef,
) -> Result<String, QmError> {
    run(&svc, move |s| s.engine_structure_key(&folder, &sprite)).await
}

/// A structure to edit: its picture, the game's floors, its saved profile.
#[tauri::command]
#[specta::specta]
pub async fn engine_structure_open(
    svc: Svc<'_>,
    folder: String,
    key: String,
    text: Option<String>,
) -> Result<StructureOpened, QmError> {
    run(&svc, move |s| {
        s.engine_structure_open(&folder, &key, text.as_deref())
    })
    .await
}

/// Saves a profile into the mod's structures.toml, or takes it out.
#[tauri::command]
#[specta::specta]
pub async fn engine_structure_save(
    svc: Svc<'_>,
    folder: String,
    req: StructureSaveRequest,
    expected_hash: Option<String>,
) -> Result<StructureSaved, QmError> {
    run(&svc, move |s| {
        s.engine_structure_save(&folder, req, expected_hash.as_deref())
    })
    .await
}

/// The game's debris pieces for a vehicle (their sizes), for the debris maker.
#[tauri::command]
#[specta::specta]
pub async fn engine_debris_info(svc: Svc<'_>, tag: String) -> Result<DebrisInfo, QmError> {
    run(&svc, move |s| s.engine_debris_info(&tag)).await
}

/// Writes debris pieces cut in the launcher into a workspace mod.
#[tauri::command]
#[specta::specta]
pub async fn engine_debris_save(
    svc: Svc<'_>,
    folder: String,
    req: DebrisSaveRequest,
) -> Result<DebrisSaved, QmError> {
    run(&svc, move |s| s.engine_debris_save(&folder, req)).await
}

/// The game's wreck for a vehicle (its image, size, body and turret), for the wreck maker.
#[tauri::command]
#[specta::specta]
pub async fn engine_wreck_info(svc: Svc<'_>, tag: String) -> Result<WreckInfo, QmError> {
    run(&svc, move |s| s.engine_wreck_info(&tag)).await
}

/// Writes a wreck drawn in the launcher into a workspace mod.
#[tauri::command]
#[specta::specta]
pub async fn engine_wreck_save(
    svc: Svc<'_>,
    folder: String,
    req: WreckSaveRequest,
) -> Result<WreckSaved, QmError> {
    run(&svc, move |s| s.engine_wreck_save(&folder, req)).await
}

/// The game's crater images and their sizes, for the crater maker.
#[tauri::command]
#[specta::specta]
pub async fn engine_crater_info(svc: Svc<'_>) -> Result<CraterInfo, QmError> {
    run(&svc, move |s| s.engine_crater_info()).await
}

/// Writes a crater drawn in the launcher into a workspace mod.
#[tauri::command]
#[specta::specta]
pub async fn engine_crater_save(
    svc: Svc<'_>,
    folder: String,
    req: CraterSaveRequest,
) -> Result<CraterSaved, QmError> {
    run(&svc, move |s| s.engine_crater_save(&folder, req)).await
}

/// The game's vehicles, and which of them a workspace mod changes, for the Vehicles view.
#[tauri::command]
#[specta::specta]
pub async fn engine_vehicle_list(
    svc: Svc<'_>,
    folder: String,
) -> Result<Vec<VehicleChoice>, QmError> {
    run(&svc, move |s| s.engine_vehicle_list(&folder)).await
}

/// A vehicle put together as the game draws it with a workspace mod on.
#[tauri::command]
#[specta::specta]
pub async fn engine_vehicle_view(
    svc: Svc<'_>,
    folder: String,
    tag: String,
    variant: Option<String>,
    edits: Option<VehicleEdits>,
) -> Result<VehicleView, QmError> {
    run(&svc, move |s| {
        s.engine_vehicle_view(&folder, &tag, variant, edits)
    })
    .await
}

/// Writes a vehicle's edited turrets and overlays back where each list came from.
#[tauri::command]
#[specta::specta]
pub async fn engine_vehicle_save(
    svc: Svc<'_>,
    folder: String,
    tag: String,
    variant: Option<String>,
    edits: VehicleEdits,
    expected_hash: Option<String>,
) -> Result<VehicleSaved, QmError> {
    run(&svc, move |s| {
        s.engine_vehicle_save(&folder, &tag, variant, edits, expected_hash.as_deref())
    })
    .await
}

/// Runs a vehicle's turrets against target markers with the code the game runs.
#[tauri::command]
#[specta::specta]
pub async fn engine_vehicle_turrets_run(
    svc: Svc<'_>,
    folder: String,
    tag: String,
    req: TurretRunRequest,
) -> Result<TurretRun, QmError> {
    run(&svc, move |s| {
        s.engine_vehicle_turrets_run(&folder, &tag, req)
    })
    .await
}

/// Opens a workspace mod's folder in Explorer; the folder is checked by the backend.
#[tauri::command]
#[specta::specta]
pub async fn engine_reveal(svc: Svc<'_>, folder: String) -> Result<(), QmError> {
    run(&svc, move |s| {
        let path = s.engine_project_dir_public(&folder)?;
        open_folder(&path)
    })
    .await
}

// ---- Patch Studio (QM Engine, Stage B) ----

#[tauri::command]
#[specta::specta]
pub async fn studio_game_files(svc: Svc<'_>) -> Result<StudioGameFiles, QmError> {
    run(&svc, move |s| s.studio_game_files()).await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_game_file(
    svc: Svc<'_>,
    path: String,
    with_mods: bool,
) -> Result<StudioFileText, QmError> {
    run(&svc, move |s| s.studio_game_file(&path, with_mods)).await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_matches(
    svc: Svc<'_>,
    path: String,
    lines: String,
    with_mods: bool,
) -> Result<StudioMatches, QmError> {
    run(&svc, move |s| s.studio_matches(&path, &lines, with_mods)).await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_patches(svc: Svc<'_>, folder: String) -> Result<StudioPatches, QmError> {
    run(&svc, move |s| s.studio_patches(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_patch_ids(svc: Svc<'_>, folder: String) -> Result<Vec<StudioPatchId>, QmError> {
    run(&svc, move |s| s.studio_patch_ids(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_preview(
    svc: Svc<'_>,
    folder: String,
    draft: PatchDraft,
    editing: Option<StudioPatchRef>,
    with_mods: bool,
) -> Result<StudioPreview, QmError> {
    run(&svc, move |s| {
        s.studio_preview(&folder, &draft, editing.as_ref(), with_mods)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_save(
    svc: Svc<'_>,
    folder: String,
    draft: PatchDraft,
    editing: Option<StudioPatchRef>,
    expected_hash: Option<String>,
) -> Result<StudioSaved, QmError> {
    run(&svc, move |s| {
        s.studio_save(&folder, &draft, editing.as_ref(), expected_hash.as_deref())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn studio_remove(
    svc: Svc<'_>,
    folder: String,
    at: StudioPatchRef,
    expected_hash: Option<String>,
) -> Result<String, QmError> {
    run(&svc, move |s| {
        s.studio_remove(&folder, &at, expected_hash.as_deref())
    })
    .await
}

// ---- Test in game and Release helper (QM Engine, Stages C and E) ----

#[tauri::command]
#[specta::specta]
pub async fn engine_test_plan(svc: Svc<'_>, folder: String) -> Result<EngineTestPlan, QmError> {
    run(&svc, move |s| s.engine_test_plan(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn engine_test_launch(
    svc: Svc<'_>,
    folder: String,
    how: LiveTest,
) -> Result<GameStatus, QmError> {
    run(&svc, move |s| s.engine_test_launch(&folder, how)).await
}

/// Ends the test that runs: the game saves and closes by itself.
#[tauri::command]
#[specta::specta]
pub async fn engine_test_stop(svc: Svc<'_>) -> Result<(), QmError> {
    run(&svc, |s| s.engine_test_stop()).await
}

/// Whether a test runs that listens to QM Engine.
#[tauri::command]
#[specta::specta]
pub async fn engine_live_ready(svc: Svc<'_>) -> Result<bool, QmError> {
    run(&svc, |s| Ok(s.engine_live_ready())).await
}

/// Runs Lua in the test that runs, and gives what it prints and returns.
#[tauri::command]
#[specta::specta]
pub async fn engine_live_run(svc: Svc<'_>, code: String) -> Result<LiveAnswer, QmError> {
    run(&svc, move |s| s.engine_live_run(&code)).await
}

/// Hands the test that runs what changed in the mod's data tables, without starting it again.
#[tauri::command]
#[specta::specta]
pub async fn engine_live_send(svc: Svc<'_>, folder: String) -> Result<LiveSent, QmError> {
    run(&svc, move |s| s.engine_live_send(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn release_info(svc: Svc<'_>, folder: String) -> Result<ReleaseInfo, QmError> {
    run(&svc, move |s| s.release_info(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn release_prepare(
    svc: Svc<'_>,
    folder: String,
    version: String,
    lines: Vec<String>,
) -> Result<(), QmError> {
    run(&svc, move |s| s.release_prepare(&folder, &version, &lines)).await
}

#[tauri::command]
#[specta::specta]
pub async fn release_pack(svc: Svc<'_>, folder: String) -> Result<ReleaseZip, QmError> {
    run(&svc, move |s| s.release_pack(&folder)).await
}

#[tauri::command]
#[specta::specta]
pub async fn release_changes(svc: Svc<'_>, folder: String) -> Result<Vec<ReleaseChange>, QmError> {
    run(&svc, move |s| s.release_changes(&folder)).await
}

/// The pictures, sounds and fonts of a workspace mod that none of its files names.
#[tauri::command]
#[specta::specta]
pub async fn release_unnamed(svc: Svc<'_>, folder: String) -> Result<Vec<UnnamedFile>, QmError> {
    run(&svc, move |s| s.release_unnamed(&folder)).await
}

/// Opens the folder a workspace mod's release zips go to; the path is the backend's.
#[tauri::command]
#[specta::specta]
pub async fn release_reveal(svc: Svc<'_>, folder: String) -> Result<(), QmError> {
    run(&svc, move |s| {
        let path = s.release_folder(&folder)?;
        open_folder(&path)
    })
    .await
}

// ---- Templates (QM Engine, Stage D) ----

#[tauri::command]
#[specta::specta]
pub async fn templates_list(svc: Svc<'_>) -> Result<Vec<TemplateInfo>, QmError> {
    run(&svc, move |s| Ok(s.templates_list())).await
}

#[tauri::command]
#[specta::specta]
pub async fn template_preview(svc: Svc<'_>, id: String) -> Result<Vec<TemplateFileView>, QmError> {
    run(&svc, move |s| s.template_preview(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn template_create(
    svc: Svc<'_>,
    id: String,
    name: String,
    mod_id: String,
) -> Result<String, QmError> {
    run(&svc, move |s| s.template_create(&id, &name, &mod_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn template_add_preview(
    svc: Svc<'_>,
    folder: String,
    id: String,
) -> Result<TemplateAddPreview, QmError> {
    run(&svc, move |s| s.template_add_preview(&folder, &id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn template_add(
    svc: Svc<'_>,
    folder: String,
    id: String,
) -> Result<Vec<String>, QmError> {
    run(&svc, move |s| s.template_add(&folder, &id)).await
}
