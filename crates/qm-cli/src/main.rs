use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use qm_core::patch::table::PatchTable;
use qm_manager::{
    lint_mod_directory, package_mod_release, register_windows_protocols, resolve_load_order,
    scaffold_new_mod, simulate_and_analyze_patches_with, ConflictResolutionSuggestion,
    DetectedConflict, LaunchMethod, QuarterMasterPaths, SimulationOptions,
};
use qm_schema::{compare_saves, generate_mod_json_schema, generate_qm_toml_schema};
use qm_service::ops::modpacks::{ModpackPreview, ModpackSource};
use qm_service::testing::{NullSink, RecordingSink};
use qm_service::{ErrorKind, GameStage, JobId, LaunchRequest, QmError, QmEvent, Service, Win32Probe};

fn print_help() {
    let templates: Vec<String> = qm_manager::templates::templates()
        .iter()
        .map(|t| format!("          {:<22} {}", t.id, t.name))
        .collect();
    println!(
        r#"qm {version}: the QuarterMaster command line, for making and checking Mud and Blood mods.
It works on the same mods, profiles and saves as the QuarterMaster launcher.

USAGE
  qm <command> [options]        qm --help        qm --version

MAKING A MOD
  new <id> "<name>" [--template <t>] [--author <name>] [--dir <folder>]
        Create a mod folder named after <name> in the current folder (or --dir).
        <id> is the mod's permanent id: lowercase letters, digits, _ and -.
        Templates (default: first-patch; the Mod Engine shows each with its wiki section):
{templates}
  lint <mod_dir> [--fix]
        Check one mod before you release it: mod.json, every patch run against the game's
        own files (a pattern that matches nothing is an error), its Lua compiled with the
        game's Lua, config.toml, faction.toml, and a list of what the code can do (run
        programs, use the network, ...). --fix lists the feature names the mod uses in
        mod.json's qm_features.
  faction check <mod_dir> [--json]
        Check a faction mod's faction.toml and files, and list what it changes.
  language check <folder-or-zip>
        Check a language pack as the launcher and the game do, and count the texts it
        still lacks.
  pack <mod_dir> [--out <folder>]
        Build the release zip (<ModFolder>.zip) and print its SHA-256 entry.
  schema [--out <folder>]
        Write the editor schemas mod.schema.json, qm.schema.json, faction.schema.json,
        structures.schema.json and sounds.schema.json (default folder: schemas).

TESTING MODS TOGETHER
  validate [--mod-dir <folder>] [--json]
        Work out the load order of a folder of mods and run all their patches together,
        without the game. Reports patches that fail and conflicts between mods, with
        suggested fixes. The folder is --mod-dir, else your workspace mods folder when one
        is set, else the active profile's mods.
  test-patches [--target <file.lua>] [--mod-dir <folder>]
        List, for each game file, the patches that ran on it, in order, with their result.
        --target shows one file only.
  watch [--relaunch]
        Keep watching the workspace mods folder and run validate each time a file is
        saved. --relaunch also starts the game. One that qm watch started is closed and
        started again; any other is left alone. Stop with Ctrl+C.
  launch [--profile <id>] [--vanilla] [--steam | --direct]
        Start the game with a profile (default: the active one). --vanilla starts it
        without mods, with the save backed up first. Waits until the game closes.

LIBRARY, PROFILES AND SAVES
  status                               Game path and version, installed mods, profiles, recent crashes.
  import <zip-or-folder> [--unmanaged] Copy a mod (or a pack of several) into the library.
                                       --unmanaged accepts a folder with no mod files in it.
  sync-workspace [<folder>]            Copy every mod of the workspace mods folder into the library.
                                       On the Workspace side the library links to the folder instead.
  verify-library                       Check that no installed mod's files were changed.
  profile list | activate <id> | clone <src> <new_id> [<name>] | diff <a> <b>
  profile export-code <id>             Print a share code (QM2-...) for a profile.
  profile import-code <code> [<name>]  Make a profile from a share code, downloading its mods from
                                       the mod list.
  save list | inspect [<id>] | backup <id> [<label>] | restore <id> <backup_id> | compare <a> <b>

OTHER
  ui                                   Open the QuarterMaster launcher.
  register-protocols                   Let Windows open qm:// links and .qmpack files with QuarterMaster
                                       (for this user account only).

The modding wiki explains every file a mod can have: https://gamiseus.github.io/wiki/
"#,
        version = qm_core::QM_VERSION,
        templates = templates.join("\n"),
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" || args[0] == "help" {
        print_help();
        return ExitCode::SUCCESS;
    }
    if args[0] == "--version" || args[0] == "-V" || args[0] == "version" {
        println!("qm {}", qm_core::QM_VERSION);
        return ExitCode::SUCCESS;
    }

    // `qm://` links and `.qmpack` files registered to `qm` itself (no launcher beside it).
    if args[0].starts_with("qm://") {
        return handle_url_scheme(&args[0]);
    }
    if args[0] == "--url" {
        if let Some(u) = args.get(1) {
            return handle_url_scheme(u);
        }
    }
    if args[0] == "--import-pack" {
        if let Some(pack_path) = args.get(1) {
            let (svc, sink) = recording_service(&QuarterMasterPaths::resolve(None));
            let path = PathBuf::from(pack_path);
            let result = svc
                .modpack_inspect(&path)
                .map_err(|e| e.message)
                .and_then(|preview| {
                    println!("{}", import_summary(&preview, "The modpack"));
                    run_import(
                        &svc,
                        &sink,
                        svc.modpack_import(path, preview.name.clone(), None),
                    )
                });
            return match result {
                Ok(id) => {
                    println!("Imported '{pack_path}' as profile '{id}'.");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Failed to import the modpack: {e}");
                    ExitCode::FAILURE
                }
            };
        }
    }

    let paths = QuarterMasterPaths::resolve(None);
    let settings = paths.load_settings();

    // Seed an empty library from the workspace mods folder, once per folder.
    if let Some(ref ws_mods) = settings.workspace_mods_dir {
        let _ = paths.seed_library_from_workspace(ws_mods);
    }

    let cmd = args[0].as_str();
    let rest = &args[1..];

    let result = match cmd {
        "status" => cmd_status(&paths),
        "ui" | "gui" => cmd_ui(rest),
        "launch" => cmd_launch(&paths, rest),
        "validate" => cmd_validate(&paths, rest),
        "test-patches" => cmd_test_patches(&paths, rest),
        "import" => cmd_import(&paths, rest),
        "sync-workspace" => cmd_sync_workspace(&paths, rest),
        "verify-library" => cmd_verify_library(&paths),
        "profile" => cmd_profile(&paths, rest),
        "save" => cmd_save(&paths, rest),
        "lint" => cmd_lint(&paths, rest),
        "pack" => cmd_pack(rest),
        "new" => cmd_new(rest),
        "watch" => cmd_watch(&paths, rest),
        "register-protocols" => cmd_register_protocols(),
        "schema" => cmd_schema(rest),
        "faction" => cmd_faction(rest),
        "language" => cmd_language(rest),
        other => Err(format!(
            "Unknown command '{other}'. Run `qm --help` for usage."
        )),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[ERROR] {e}");
            ExitCode::FAILURE
        }
    }
}

fn handle_url_scheme(url: &str) -> ExitCode {
    println!("[QM URL Handler] Received URL: {url}");
    if let Some(code_rest) = url.strip_prefix("qm://import-profile?code=") {
        let (svc, sink) = recording_service(&QuarterMasterPaths::resolve(None));
        let preview = match svc.profile_code_inspect(code_rest) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Invalid profile code in URL: {}", e.message);
                return ExitCode::FAILURE;
            }
        };
        // A link on a web page can open this handler: nothing is made or downloaded until
        // the person at the keyboard says so.
        println!("{}", import_summary(&preview, "A link"));
        print!("Add this profile? [y/N] ");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut answer = String::new();
        let read = std::io::stdin().read_line(&mut answer);
        if read.is_err() || !is_yes(&answer) {
            println!("Nothing was added.");
            return ExitCode::SUCCESS;
        }
        let job = svc.profile_import_code(code_rest, preview.name.clone(), None);
        return match run_import(&svc, &sink, job) {
            Ok(id) => {
                println!("Imported profile '{}' (id: {id})", shown(&preview.name, 64));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Failed to import the profile: {e}");
                ExitCode::FAILURE
            }
        };
    }
    println!("This link is not one QuarterMaster knows. Nothing was done.");
    ExitCode::SUCCESS
}

/// Only a clear yes counts; anything else, also no input at all, is a no.
fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// `s` on one line with control characters dropped, at most `max` characters: text from a
/// link is shown in the console as it is otherwise.
fn shown(s: &str, max: usize) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    let mut out: String = clean.chars().take(max).collect();
    if clean.chars().count() > max {
        out.push_str("...");
    }
    out
}

/// What a profile link would add, for the question before it is added.
/// What an import would add, and where each mod comes from.
fn import_summary(preview: &ModpackPreview, who: &str) -> String {
    let mut out = format!(
        "{who} wants to add the profile \"{}\" with {} mod(s):",
        shown(&preview.name, 64),
        preview.mods.len()
    );
    for m in preview.mods.iter().take(20) {
        let from = match m.source {
            ModpackSource::Installed => "installed",
            ModpackSource::Bundled => "in the pack",
            ModpackSource::Download => "downloaded from the mod list",
            ModpackSource::Missing => "missing: not installed, not in the mod list",
        };
        let version = m.other_version.as_deref().unwrap_or(&m.version);
        out.push_str(&format!(
            "\n  - {} {} ({from})",
            shown(&m.name, 48),
            shown(version, 16)
        ));
        if let Some(why) = &m.skipped {
            out.push_str(&format!("; {why}, so the game skips it"));
        }
    }
    if preview.mods.len() > 20 {
        out.push_str(&format!("\n  ... and {} more", preview.mods.len() - 20));
    }
    out
}

/// A service whose job results can be read back.
fn recording_service(paths: &QuarterMasterPaths) -> (Service, Arc<RecordingSink>) {
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(paths.clone(), sink.clone(), Arc::new(Win32Probe));
    (svc, sink)
}

/// Waits for an import job; returns the new profile's id.
fn run_import(
    svc: &Service,
    sink: &RecordingSink,
    job: Result<JobId, QmError>,
) -> Result<String, String> {
    let id = job.map_err(|e| e.message)?;
    svc.jobs()
        .wait_for(id, std::time::Duration::from_secs(3600));
    sink.events()
        .into_iter()
        .find_map(|e| match e {
            QmEvent::JobFinished {
                id: got,
                error,
                output,
                ..
            } if got == id => Some(match error {
                Some(e) => Err(e.message),
                None => output.ok_or_else(|| "The import made no profile.".to_string()),
            }),
            _ => None,
        })
        .unwrap_or_else(|| Err("The import did not finish.".to_string()))
}

fn cmd_ui(args: &[String]) -> Result<(), String> {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let launcher_exe = exe_dir.join("qm-launcher.exe");
    let status = std::process::Command::new(&launcher_exe)
        .args(args)
        .status()
        .map_err(|e| format!("Failed to start {}: {e}", launcher_exe.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err("qm-launcher exited with non-zero status".to_string())
    }
}

fn cmd_status(paths: &QuarterMasterPaths) -> Result<(), String> {
    let settings = paths.load_settings();
    println!("========================================================");
    println!("QuarterMaster {} status", qm_core::QM_VERSION);
    println!("========================================================");
    println!(
        "Data Root      : {} (Portable: {})",
        paths.root_dir.display(),
        paths.is_portable
    );
    println!(
        "Game Executable: {}",
        settings
            .game_exe_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Not found".to_string())
    );
    if let Some(ref exe) = settings.game_exe_path {
        if let Ok(info) = paths.ensure_vanilla_cache(exe) {
            println!(
                "Game Version   : {} (SHA-256: {}..., {} vanilla Lua files cached)",
                info.game_version,
                &info.exe_sha256[..12],
                info.lua_file_count
            );
        }
    }
    println!(
        "Save Directory : {}",
        settings
            .save_dir_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Not found".to_string())
    );

    let mods = paths.list_installed_mods();
    println!("\nInstalled Mods in Library ({}):", mods.len());
    for m in &mods {
        println!(
            "  - {:<20} v{:<8} [Priority {:>3}] ({} patches, category: {})",
            m.manifest.id,
            m.manifest.version,
            m.manifest.load_priority,
            m.patch_count,
            m.manifest.category.as_deref().unwrap_or("Other")
        );
    }

    let profiles = paths.list_profiles();
    println!("\nMod Profiles ({}):", profiles.len());
    for p in &profiles {
        let active_marker = if p.id == settings.active_profile_id {
            "* ACTIVE"
        } else {
            " "
        };
        println!(
            "  {} {:<16} — {} ({} mods enabled, save slot: '{}')",
            active_marker,
            p.id,
            p.name,
            p.enabled_mods.len(),
            p.linked_save_profile_id
        );
    }

    let crashes = paths.list_crash_reports();
    println!("\nRecorded Crash Reports: {}", crashes.len());
    for c in crashes.iter().take(3) {
        println!(
            "  - [{}] {} | Suspected Mod: {:?}",
            c.id, c.error_message, c.suspected_mod_id
        );
        if let Some(f) = c.findings.first() {
            println!("      {} ({} confidence)", f.text, f.confidence);
        }
    }
    Ok(())
}

/// The profile, method and `--vanilla` (without mods) of `qm launch`'s arguments.
fn launch_args(active: String, args: &[String]) -> (String, Option<LaunchMethod>, bool) {
    let mut profile_id = active;
    let mut method_override = None;
    let mut without_mods = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--profile" | "-p" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    profile_id = val.clone();
                }
            }
            "--vanilla" | "-v" => without_mods = true,
            "--steam" => method_override = Some(LaunchMethod::SteamUrl),
            "--direct" => method_override = Some(LaunchMethod::DirectExe),
            _ => {}
        }
        i += 1;
    }
    (profile_id, method_override, without_mods)
}

fn cmd_launch(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let active = paths.load_settings().active_profile_id;
    let (profile_id, method_override, without_mods) = launch_args(active, args);
    let svc = new_service(paths);
    start_launch(&svc, &profile_id, method_override, without_mods)?;
    let ended = wait_for_game(&svc);
    offer_to_put_the_save_back(&svc);
    ended
}

/// A yes or no question on the console; `None` when nobody is there to answer.
fn ask(question: &str) -> Option<bool> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return None;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok()?;
    Some(line.trim().eq_ignore_ascii_case("y") || line.trim().eq_ignore_ascii_case("yes"))
}

/// After a launch without the profile's mods: the save can go back to its backup. With nobody to
/// ask, the launcher asks the next time it opens.
fn offer_to_put_the_save_back(svc: &Service) {
    let Some(offer) = svc.save_put_back_offer() else {
        return;
    };
    println!("The save was backed up before this launch without mods.");
    let Some(put_back) = ask("Put it back as it was? Progress made in this run is lost.") else {
        println!(
            "To put it back: qm save restore {} {}",
            offer.slot_id, offer.backup_id
        );
        return;
    };
    match svc.save_put_back_answer(&offer, put_back) {
        Ok(()) if put_back => println!("The save is back to how it was before the launch."),
        Ok(()) => {}
        Err(e) => eprintln!("{}", fmt_err(&e)),
    }
}

fn new_service(paths: &QuarterMasterPaths) -> Service {
    Service::new(paths.clone(), Arc::new(NullSink), Arc::new(Win32Probe))
}

/// Recovers any interrupted game-folder transaction, then launches through the service.
fn start_launch(
    svc: &Service,
    profile_id: &str,
    method: Option<LaunchMethod>,
    without_mods: bool,
) -> Result<GameStage, String> {
    // Never recover under a live game; game_status also attaches to a running game.
    if svc.game_status().is_busy() {
        return Err(fmt_err(&QmError::game_running()));
    }
    match svc.recover() {
        Ok(Some(msg)) => println!("{msg}"),
        Ok(None) => {}
        Err(e) => return Err(fmt_err(&e)),
    }
    let mut req = LaunchRequest {
        profile_id: profile_id.to_string(),
        method,
        without_mods,
        without_backup: false,
    };
    let mut started = svc.game_launch(req.clone());
    if let Err(e) = &started {
        if e.kind == ErrorKind::BackupFailed {
            println!("{}", fmt_err(e));
            if ask("Launch without a backup of the save?") == Some(true) {
                req.without_backup = true;
                started = svc.game_launch(req);
            }
        }
    }
    started.map(|st| st.stage).map_err(|e| fmt_err(&e))
}

fn fmt_err(e: &QmError) -> String {
    match &e.details {
        Some(d) if !d.is_empty() => format!("{} ({d})", e.message),
        _ => e.message.clone(),
    }
}

fn describe_stage(stage: &GameStage) -> String {
    match stage {
        GameStage::Idle => "Game closed; game folder is clean.".to_string(),
        GameStage::Deploying => "Preparing the game folder...".to_string(),
        GameStage::WaitingForSteam => "Waiting for Steam to start the game...".to_string(),
        GameStage::Running { pid } => format!("Mud and Blood is running (PID: {pid})."),
        GameStage::CleaningUp => "Game exited; cleaning up the game folder...".to_string(),
        GameStage::Failed { .. } => String::new(),
    }
}

/// Polls the game status every 500 ms, printing each stage change once, until Idle or Failed.
fn wait_for_game(svc: &Service) -> Result<(), String> {
    let mut last: Option<GameStage> = None;
    loop {
        let st = svc.game_status();
        if last.as_ref() != Some(&st.stage) {
            // Failed is reported once by the caller as the error.
            if !matches!(st.stage, GameStage::Failed { .. }) {
                println!("{}", describe_stage(&st.stage));
            }
            last = Some(st.stage.clone());
        }
        match st.stage {
            GameStage::Idle => return Ok(()),
            GameStage::Failed { reason } => return Err(reason),
            _ => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    }
}

/// The game's own Lua (`lua51.dll` beside the exe), when it is there.
fn game_lua(game_exe: Option<&Path>) -> Option<qm_core::compile::LuaCompiler> {
    game_exe
        .and_then(Path::parent)
        .and_then(qm_core::compile::LuaCompiler::find)
        .and_then(|p| {
            qm_core::compile::LuaCompiler::load(&p)
                .map_err(|e| eprintln!("{e}"))
                .ok()
        })
}

/// Simulates `table`, compiling patched files with the game's `lua51.dll` when it is found.
fn simulate_with_compile_check(
    table: &PatchTable,
    vanilla: &std::collections::HashMap<String, String>,
    game_exe: Option<&Path>,
) -> qm_manager::SimulationReport {
    let lua = game_lua(game_exe);
    simulate_and_analyze_patches_with(
        table,
        vanilla,
        SimulationOptions {
            compiler: lua.as_ref(),
            launch: None,
        },
    )
}

fn cmd_validate(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let settings = paths.load_settings();
    let mut mod_dir_override: Option<PathBuf> = None;
    let mut json_output = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mod-dir" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    mod_dir_override = Some(PathBuf::from(p));
                }
            }
            "--json" => json_output = true,
            _ => {}
        }
        i += 1;
    }

    let (game_ver, vanilla_files) =
        paths.load_vanilla_lua_files(settings.game_exe_path.as_deref())?;

    let target_mod_dir = if let Some(d) = mod_dir_override {
        d
    } else if let Some(ref ws) = settings.workspace_mods_dir {
        ws.clone()
    } else {
        paths
            .profiles_dir
            .join(&settings.active_profile_id)
            .join("Mods")
    };

    let table = PatchTable::load_strict(&target_mod_dir).map_err(|e| {
        format!(
            "Failed to load patches from {}: {e:#}",
            target_mod_dir.display()
        )
    })?;
    let load_order = load_order_of(&table, &game_ver);
    let sim =
        simulate_with_compile_check(&table, &vanilla_files, settings.game_exe_path.as_deref());

    if json_output {
        let combined = serde_json::json!({
            "game_version": game_ver,
            "load_order": load_order,
            "load_warnings": table.plan_report.warnings,
            "simulation": sim,
        });
        println!("{}", serde_json::to_string_pretty(&combined).unwrap());
        return Ok(());
    }

    println!("========================================================");
    println!(
        "QuarterMaster Offline Validation & Conflict Report (Game v{})",
        game_ver
    );
    println!("Mod Directory: {}", target_mod_dir.display());
    println!("========================================================");
    println!("\nResolved Topological Load Order:");
    for entry in &load_order.ordered_mods {
        println!(
            "  #{:<2} [Priority {:>3}] {:<20} v{:<8} | {}",
            entry.order_index,
            entry.effective_priority,
            entry.mod_id,
            entry.version,
            entry.reasons.join("; ")
        );
    }

    // Notes from reading the mods, such as a second copy of a mod id that was skipped.
    if !table.plan_report.warnings.is_empty() {
        println!("\nLoad Warnings:");
        for w in &table.plan_report.warnings {
            println!("  - {w}");
        }
    }

    if !load_order.diagnostics.is_empty() {
        println!("\nDependency & Compatibility Diagnostics:");
        for d in &load_order.diagnostics {
            println!("  [{:?}] {}: {}", d.severity, d.mod_id, d.message);
        }
    }

    println!(
        "\nOffline Patch Simulation Summary: {}/{} patches applied cleanly across {} files ({} broken anchors)",
        sim.applied_patches,
        sim.total_patches,
        sim.files_touched.len(),
        sim.broken_anchors
    );

    for f in &sim.files_touched {
        println!(
            "  - {:<24} ({:>5} -> {:>5} lines) | Mods: {}",
            f.target_file,
            f.original_line_count,
            f.patched_line_count,
            f.mods_touching.join(", ")
        );
    }

    print!("{}", conflicts_text(&sim.conflicts));

    Ok(())
}

/// The load order of the mods `table` was read from, with the priorities they got there.
fn load_order_of(table: &PatchTable, game_ver: &str) -> qm_manager::LoadOrderResolution {
    use qm_schema::ModManifest;
    let mut priorities = std::collections::HashMap::new();
    let manifests: Vec<ModManifest> = table
        .mods
        .iter()
        .map(|m| {
            let mut manifest =
                ModManifest::from_path(&m.base.join("mod.json")).unwrap_or_else(|_| {
                    // A zip, or a folder with no mod.json: what the loader read of it.
                    let name = m.name.clone().unwrap_or_else(|| m.folder.clone());
                    let version = m.version.clone().unwrap_or_else(|| "0.0.0".to_string());
                    let mut out = ModManifest::new(m.id.clone(), name, version);
                    out.load_priority = m.priority;
                    let r = &mut out.relationships;
                    let any = |id: &String| (id.clone(), "*".to_string());
                    r.requires = m.requires.iter().map(any).collect();
                    r.load_after = m.load_after.iter().cloned().collect();
                    r.load_before = m.load_before.iter().cloned().collect();
                    r.provides = m.provides.iter().cloned().collect();
                    out
                });
            manifest.id = m.id.clone();
            if manifest.load_priority != m.priority {
                priorities.insert(m.id.clone(), m.priority);
            }
            manifest
        })
        .collect();
    resolve_load_order(&manifests, &priorities, &Default::default(), Some(game_ver))
}

/// The conflicts section of `test-patches`. Info notes (severity "info": `multi_match`, the
/// semantic notes) are not conflicts: they are listed apart, and with only notes the run still
/// reports no errors.
fn conflicts_text(all: &[DetectedConflict]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let (notes, conflicts): (Vec<&DetectedConflict>, Vec<&DetectedConflict>) =
        all.iter().partition(|c| c.severity == "info");
    if !conflicts.is_empty() {
        let _ = writeln!(
            out,
            "\nDetected Conflicts & 3-Tier Resolutions ({}):",
            conflicts.len()
        );
        for c in &conflicts {
            let _ = writeln!(
                out,
                "  [{}] {} — {}",
                c.severity.to_uppercase(),
                c.target_file,
                c.description
            );
            for sug in &c.suggestions {
                let line = match sug {
                    ConflictResolutionSuggestion::SwapModOrder { explanation, .. } => {
                        format!("[Tier 1 Auto-Order Fix] {explanation}")
                    }
                    ConflictResolutionSuggestion::GenerateGluePatch { explanation, .. } => {
                        format!("[Tier 2 Compatibility Patch, checked before it is applied] {explanation}")
                    }
                    ConflictResolutionSuggestion::SelectWinner { explanation, .. } => {
                        format!("[Tier 3 Winner Picker] {explanation}")
                    }
                    ConflictResolutionSuggestion::ApplyAs { explanation, .. } => {
                        format!("[Separate Edits, in the launcher] {explanation}")
                    }
                    ConflictResolutionSuggestion::SkipHunk { explanation, .. } => {
                        format!("[Keep One Change, in the launcher] {explanation}")
                    }
                };
                let _ = writeln!(out, "    -> {line}");
            }
        }
    } else {
        let _ = writeln!(out, "\nZero broken anchors or errors detected.");
    }
    if !notes.is_empty() {
        let _ = writeln!(out, "\nNotes ({}):", notes.len());
        for c in &notes {
            let _ = writeln!(out, "  [INFO] {} — {}", c.target_file, c.description);
        }
    }
    out
}

fn cmd_test_patches(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let settings = paths.load_settings();
    let mut target_filter: Option<String> = None;
    let mut mod_dir_override: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--target" | "-t" => {
                i += 1;
                target_filter = args.get(i).cloned();
            }
            "--mod-dir" => {
                i += 1;
                mod_dir_override = args.get(i).map(PathBuf::from);
            }
            _ => {}
        }
        i += 1;
    }

    let (_game_ver, vanilla_files) =
        paths.load_vanilla_lua_files(settings.game_exe_path.as_deref())?;
    let target_mod_dir = mod_dir_override
        .or(settings.workspace_mods_dir)
        .unwrap_or_else(|| {
            paths
                .profiles_dir
                .join(&settings.active_profile_id)
                .join("Mods")
        });

    let table = PatchTable::load_strict(&target_mod_dir).map_err(|e| format!("{e:#}"))?;
    let sim =
        simulate_with_compile_check(&table, &vanilla_files, settings.game_exe_path.as_deref());

    for f in &sim.files_touched {
        if let Some(ref tf) = target_filter {
            if &f.target_file != tf && !f.target_file.ends_with(tf) {
                continue;
            }
        }
        println!(
            "=== {} (Mods: {}) ===",
            f.target_file,
            f.mods_touching.join(", ")
        );
        for rec in &f.records {
            let lines: Vec<String> = rec
                .regions
                .iter()
                .map(|r| {
                    if r.start_line == r.end_line {
                        r.start_line.to_string()
                    } else {
                        format!("{}-{}", r.start_line, r.end_line)
                    }
                })
                .collect();
            println!(
                "  [{:?}] priority {:>3} | {:<18} | {:<32} matched {}, lines {}",
                rec.status,
                rec.priority,
                rec.mod_id,
                rec.patch_name,
                rec.matched_count,
                if lines.is_empty() {
                    "none".to_string()
                } else {
                    lines.join(", ")
                }
            );
        }
    }
    Ok(())
}

fn cmd_import(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let source = args
        .first()
        .ok_or_else(|| "Usage: qm import <path-to-zip-or-folder> [--unmanaged]".to_string())?;
    let allow_unmanaged = args.iter().any(|a| a == "--unmanaged");
    let summary = paths.import_mod_from_path(Path::new(source), None, allow_unmanaged)?;
    println!(
        "Successfully imported {} mod(s) (Multi-mod pack: {}):",
        summary.imported_mods.len(),
        summary.was_multi_mod_pack
    );
    for m in &summary.imported_mods {
        println!(
            "  - {} ({}) v{} -> {}",
            m.manifest.name,
            m.manifest.id,
            m.manifest.version,
            m.install_path.display()
        );
    }
    Ok(())
}

fn cmd_sync_workspace(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let settings = paths.load_settings();
    let dir = args
        .first()
        .map(PathBuf::from)
        .or(settings.workspace_mods_dir)
        .ok_or_else(|| "Workspace mods directory not specified or detected.".to_string())?;
    let synced = paths.sync_workspace_mods(&dir)?;
    println!(
        "{} {} mod(s) from {} into library:",
        if paths.workspace_mode {
            "Linked"
        } else {
            "Synced"
        },
        synced.len(),
        dir.display()
    );
    for m in synced {
        println!(
            "  - {} ({}) v{}",
            m.manifest.name, m.manifest.id, m.manifest.version
        );
    }
    Ok(())
}

fn cmd_verify_library(paths: &QuarterMasterPaths) -> Result<(), String> {
    let results = paths.verify_library();
    println!(
        "Verifying SHA-256 integrity of {} library mod(s):",
        results.len()
    );
    for (id, ver, res) in results {
        if res.is_pristine {
            println!("  ok {:<20} v{:<8} unchanged", id, ver);
        } else {
            println!(
                "  !! {:<20} v{:<8} changed: {:?}, missing: {:?}, added: {:?}",
                id, ver, res.modified, res.missing, res.untracked
            );
        }
    }
    Ok(())
}

fn cmd_profile(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let settings = paths.load_settings();
            for p in paths.list_profiles() {
                let mark = if p.id == settings.active_profile_id {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{} {:<16} | {:<28} | Mods: {:?} | Save: {}",
                    mark, p.id, p.name, p.enabled_mods, p.linked_save_profile_id
                );
            }
            Ok(())
        }
        "activate" => {
            let id = args
                .get(1)
                .ok_or_else(|| "Usage: qm profile activate <profile_id>".to_string())?;
            let plan = paths.activate_profile(id)?;
            println!(
                "Activated profile '{}' ({} mods linked into game Mods junction).",
                plan.profile_id,
                plan.enabled_mods.len()
            );
            Ok(())
        }
        "clone" => {
            let src = args.get(1).ok_or("Missing source profile ID")?;
            let new_id = args.get(2).ok_or("Missing new profile ID")?;
            let new_name = args.get(3).map(|s| s.as_str()).unwrap_or(new_id);
            let p = paths.clone_profile(src, new_id, new_name)?;
            println!("Cloned profile '{}' -> '{}' ({})", src, p.id, p.name);
            Ok(())
        }
        "diff" => {
            let a = args.get(1).ok_or("Missing profile A ID")?;
            let b = args.get(2).ok_or("Missing profile B ID")?;
            let diff = paths.diff_profiles(a, b)?;
            println!("{}", serde_json::to_string_pretty(&diff).unwrap());
            Ok(())
        }
        "export-code" => {
            let id = args
                .get(1)
                .ok_or("Usage: qm profile export-code <profile_id>")?;
            let shared = new_service(paths)
                .profile_export_code(id)
                .map_err(|e| e.message)?;
            println!("{}", shared.code);
            if !shared.left_out.is_empty() {
                eprintln!(
                    "Not in the mod list, so the code can't bring: {}. Share a modpack for those.",
                    shared.left_out.join(", ")
                );
            }
            Ok(())
        }
        "import-code" => {
            let code = args
                .get(1)
                .ok_or("Usage: qm profile import-code <QM2-...> [<name>]")?;
            let (svc, sink) = recording_service(paths);
            let preview = svc.profile_code_inspect(code).map_err(|e| e.message)?;
            let name = args.get(2).cloned().unwrap_or_else(|| preview.name.clone());
            println!("{}", import_summary(&preview, "The code"));
            let id = run_import(&svc, &sink, svc.profile_import_code(code, name, None))?;
            println!("Imported profile '{id}'.");
            Ok(())
        }
        other => Err(format!("Unknown profile subcommand '{other}'")),
    }
}

fn cmd_save(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let settings = paths.load_settings();
            for sp in paths.list_save_profiles() {
                let mark = if sp.id == settings.active_save_profile_id {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{} {:<16} | {:<32} | Vanilla Clean: {:<5} | Backups: {}",
                    mark,
                    sp.id,
                    sp.name,
                    sp.is_vanilla_clean,
                    sp.backups.len()
                );
            }
            Ok(())
        }
        "inspect" => {
            let settings = paths.load_settings();
            let id = args
                .get(1)
                .map(|s| s.as_str())
                .unwrap_or(&settings.active_save_profile_id);
            let summary = paths.inspect_save_profile(id)?;
            println!("========================================================");
            println!("Save Slot Inspection: '{}' ({})", id, summary.file_name);
            println!("========================================================");
            println!(
                "Area of Operations : {} (Day {})",
                summary.area_of_operations, summary.day
            );
            println!("German Commander   : {}", summary.german_commander);
            println!(
                "Campaign Progress  : Rank {} | XP {} | TP {} (Total Spent: {}) | Command {}",
                summary.rank,
                summary.experience,
                summary.tactical_points,
                summary.total_tp_spent,
                summary.command_points
            );
            println!(
                "Campaign Combat    : {} Kills | {} Casualties | Win Streak: {} | Missions: {}",
                summary.campaign_kills,
                summary.campaign_casualties,
                summary.win_streak,
                summary.missions_completed
            );
            println!(
                "Classic Progress   : Rank {} | Max Wave {} | Total Kills {} | Casualties {}",
                summary.classic_rank,
                summary.classic_max_wave,
                summary.classic_total_kills,
                summary.classic_total_casualties
            );
            println!(
                "Deployed Squad ({} soldiers):",
                summary.deployed_squad.len()
            );
            for s in &summary.deployed_squad {
                println!(
                    "  - {:<16} (Age {}, Rank {}, Lvl {}) | Weapon: {:<12} | Kills: {:>3} | HP: {:.0}/{:.0} | Skill: {}",
                    s.name, s.age, s.rank, s.level, s.weapon_tag, s.kills, s.health, s.max_health, s.skill
                );
            }
            if !summary.unknown_mod_keys.is_empty() {
                println!("Mod Option Keys in Save: {:?}", summary.unknown_mod_keys);
            }
            for d in &summary.mod_data {
                println!("Mod data (QM.Save) of {}: {}", d.mod_id, d.keys.join(", "));
            }
            Ok(())
        }
        "backup" => {
            let id = args
                .get(1)
                .ok_or("Usage: qm save backup <save_id> [label]")?;
            let label = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("Manual CLI Backup");
            let entry = paths.create_save_backup(id, label)?;
            println!(
                "Created backup '{}' for save slot '{}' ({} bytes)",
                entry.id, id, entry.size_bytes
            );
            Ok(())
        }
        "restore" => {
            let id = args
                .get(1)
                .ok_or("Usage: qm save restore <save_id> <backup_id>")?;
            let bak_id = args
                .get(2)
                .ok_or("Usage: qm save restore <save_id> <backup_id>")?;
            paths.restore_save_backup(id, bak_id)?;
            println!("Restored backup '{}' into save slot '{}'.", bak_id, id);
            Ok(())
        }
        "compare" => {
            let a = args
                .get(1)
                .ok_or("Usage: qm save compare <save_id_a> <save_id_b>")?;
            let b = args
                .get(2)
                .ok_or("Usage: qm save compare <save_id_a> <save_id_b>")?;
            let sa = paths.inspect_save_profile(a)?;
            let sb = paths.inspect_save_profile(b)?;
            let cmp = compare_saves(&sa, &sb);
            println!("{}", serde_json::to_string_pretty(&cmp).unwrap());
            Ok(())
        }
        other => Err(format!("Unknown save subcommand '{other}'")),
    }
}

fn cmd_lint(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let usage = "Usage: qm lint <mod_dir> [--fix]";
    let fix = args.iter().any(|a| a == "--fix");
    let dir = args.iter().find(|a| *a != "--fix").ok_or(usage)?;
    if let Some(other) = args.iter().find(|a| a.starts_with("--") && *a != "--fix") {
        return Err(format!("Unknown option '{other}'. {usage}"));
    }
    let settings = paths.load_settings();
    let (_gv, vanilla_files) = paths.load_vanilla_lua_files(settings.game_exe_path.as_deref())?;
    let mut report = lint_mod_directory(Path::new(dir), &vanilla_files)?;
    match game_lua(settings.game_exe_path.as_deref()) {
        Some(lua) => qm_manager::devtools::lint_mod_lua(Path::new(dir), &lua, &mut report),
        None => println!("The game's lua51.dll was not found, so the Lua files were not compiled."),
    }
    if fix {
        qm_service::ops::studio::list_requested_features(Path::new(dir), &mut report.diagnostics)
            .map_err(|e| e.to_string())?;
    } else {
        qm_manager::fold_requested_features(
            &mut report.diagnostics,
            "Run qm lint --fix to add them.",
        );
    }

    println!(
        "{} ({}): {}",
        report.mod_name,
        report.mod_id,
        if report.passed { "PASSED" } else { "FAILED" }
    );
    // A module or a copy with no pattern matches nothing by design, so there is no "of N".
    println!(
        "Patches in the mod: {}. Applied to the game's files: {}. Patterns that matched nothing: {}.",
        report.patch_count,
        report.matched_patches,
        report.zero_match_patches.len()
    );
    for d in &report.diagnostics {
        println!("  [{:?}] {}", d.severity, d.message);
    }
    if !report.security_report.capabilities.is_empty() {
        println!("What the mod's code can do (shown to players in the launcher):");
        for f in &report.security_report.findings {
            println!(
                "  - [{}] {} ({}:{}) -> `{}`",
                f.severity.to_uppercase(),
                f.capability.label(),
                f.file,
                f.line,
                f.snippet
            );
        }
    } else {
        println!("Security scan: plain Lua. It runs no programs, loads no native code, and uses no network or raw files.");
    }

    if !report.passed {
        return Err("Mod failed lint checks.".to_string());
    }
    Ok(())
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    let mod_dir = args
        .first()
        .ok_or("Usage: qm pack <mod_dir> [--out <dir>]")?;
    let mut out_dir = PathBuf::from(".");
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                i += 1;
                out_dir = PathBuf::from(args.get(i).ok_or("--out needs a folder")?);
            }
            other => {
                return Err(format!(
                    "Unknown option '{other}'. Usage: qm pack <mod_dir> [--out <folder>]"
                ))
            }
        }
        i += 1;
    }
    let (zip_path, entry) = package_mod_release(Path::new(mod_dir), &out_dir)?;
    println!("Packaged release archive: {}", zip_path.display());
    println!("{}", serde_json::to_string_pretty(&entry).unwrap());
    Ok(())
}

fn cmd_new(args: &[String]) -> Result<(), String> {
    let usage = "Usage: qm new <id> \"<name>\" [--template <t>] [--author <name>] [--dir <folder>]  (qm --help lists the templates)";
    let mod_id = args.first().filter(|a| !a.starts_with("--")).ok_or(usage)?;
    let named = args.get(1).filter(|a| !a.starts_with("--"));
    let mod_name = named.map(|s| s.as_str()).unwrap_or(mod_id);
    let mut template = "patch";
    let mut author = "Unknown";
    let mut parent_dir = PathBuf::from(".");

    let mut i = if named.is_some() { 2 } else { 1 };
    while i < args.len() {
        match args[i].as_str() {
            "--template" | "-t" => {
                i += 1;
                if let Some(t) = args.get(i) {
                    template = t.as_str();
                }
            }
            "--author" | "-a" => {
                i += 1;
                if let Some(a) = args.get(i) {
                    author = a.as_str();
                }
            }
            "--dir" | "-d" => {
                i += 1;
                if let Some(d) = args.get(i) {
                    parent_dir = PathBuf::from(d);
                }
            }
            other => return Err(format!("Unknown option '{other}'. {usage}")),
        }
        i += 1;
    }

    let created = scaffold_new_mod(&parent_dir, mod_id, mod_name, author, template)?;
    println!(
        "Created '{}' from the '{}' template in {}",
        mod_name,
        template,
        created.display()
    );
    println!("Next: cd into it and run `qm lint .`  (its README.md lists the other steps)");
    Ok(())
}

fn cmd_schema(args: &[String]) -> Result<(), String> {
    let out_dir = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("schemas"));
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

    let mod_schema = serde_json::to_string_pretty(&generate_mod_json_schema()).unwrap();
    let qm_schema = serde_json::to_string_pretty(&generate_qm_toml_schema()).unwrap();

    std::fs::write(out_dir.join("mod.schema.json"), mod_schema).map_err(|e| e.to_string())?;
    std::fs::write(out_dir.join("qm.schema.json"), qm_schema).map_err(|e| e.to_string())?;
    std::fs::write(
        out_dir.join("faction.schema.json"),
        qm_schema::faction::FACTION_JSON_SCHEMA,
    )
    .map_err(|e| e.to_string())?;
    let structures =
        serde_json::to_string_pretty(&qm_schema::structures::structures_schema()).unwrap();
    std::fs::write(out_dir.join("structures.schema.json"), structures)
        .map_err(|e| e.to_string())?;
    let sounds = serde_json::to_string_pretty(&qm_schema::sounds::sounds_schema()).unwrap();
    std::fs::write(out_dir.join("sounds.schema.json"), sounds).map_err(|e| e.to_string())?;
    println!(
        "Wrote mod.schema.json, qm.schema.json, faction.schema.json, structures.schema.json and sounds.schema.json to {}",
        out_dir.display()
    );
    Ok(())
}

/// `qm language check <folder-or-zip>`, and `qm language pack <languages folder> <out folder>`,
/// which tools/build-release.ps1 runs for the files players download.
fn cmd_language(args: &[String]) -> Result<(), String> {
    if let [cmd, languages, out] = args {
        if cmd == "pack" {
            for file in
                qm_manager::languages::pack_for_release(Path::new(languages), Path::new(out))?
            {
                println!("{}", file.display());
            }
            return Ok(());
        }
    }
    let (Some("check"), Some(source)) = (args.first().map(String::as_str), args.get(1)) else {
        return Err("Usage: qm language check <folder-or-zip>".to_string());
    };
    let report = qm_manager::languages::check_pack(Path::new(source))?;
    println!(
        "{} ({}) {}: {} game texts, {} launcher texts, {} fonts.",
        report.meta.name,
        report.meta.code,
        report.meta.version,
        report.game_texts,
        report.launcher_texts,
        report.fonts
    );
    println!(
        "Missing or the same as in English: {} of the {} game texts, {} of the {} launcher texts and {} of the {} messages (qm. keys, optional).",
        report.game_missing.len(),
        report.game_total,
        report.launcher_missing.len(),
        report.launcher_total,
        report.messages_missing,
        report.messages_total
    );
    let list = |file: &str, lines: Vec<String>| {
        if lines.is_empty() {
            return;
        }
        println!("{file}:");
        for l in lines.iter().take(20) {
            println!("  - {}", l.replace('\n', "\\n"));
        }
        if lines.len() > 20 {
            println!("  and {} more", lines.len() - 20);
        }
    };
    list("game.json", report.game_missing);
    list(
        "launcher.json",
        report
            .launcher_missing
            .iter()
            .map(|(key, english)| format!("{key}: {english}"))
            .collect(),
    );
    if report.left_out.is_empty() {
        println!("[OK] Every text of the pack can be used.");
        return Ok(());
    }
    for l in &report.left_out {
        println!("[WARN] {l}");
    }
    Err(format!(
        "{} text(s) can't be used and show in English.",
        report.left_out.len()
    ))
}

fn cmd_faction(args: &[String]) -> Result<(), String> {
    let usage = "Usage: qm faction check <mod_dir> [--json]";
    if args.first().map(|s| s.as_str()) != Some("check") {
        return Err(usage.to_string());
    }
    let dir = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .ok_or(usage)?;
    let json = args.iter().any(|a| a == "--json");
    let dir = Path::new(dir);
    if !qm_schema::faction::has_faction_file(dir) {
        return Err(format!("No faction.toml in {}", dir.display()));
    }
    let report = qm_schema::faction::load_faction(dir);

    if json {
        let diags: Vec<_> = report
            .diagnostics
            .iter()
            .map(|d| {
                serde_json::json!({
                    "severity": format!("{:?}", d.severity).to_lowercase(),
                    "message": d.message,
                })
            })
            .collect();
        let out = serde_json::json!({
            "ok": !report.has_errors(),
            "diagnostics": diags,
            "faction": report.faction,
            "other": report.other,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        for d in &report.diagnostics {
            println!("  [{:?}] {}", d.severity, d.message);
        }
        match &report.faction {
            Some(f) => {
                println!();
                println!(
                    "{} ({}) replaces the {}.",
                    f.name,
                    f.side_id,
                    f.replaces.label()
                );
                for (tag, frames) in f.frames.iter().filter(|(_, fr)| !fr.is_empty()) {
                    println!("  unit art for '{tag}': {} frames", frames.len());
                }
                print_looks(f);
                let reskins = f.weapons.iter().filter(|w| w.mode == "reskin").count();
                let new = f.weapons.len() - reskins;
                if !f.weapons.is_empty() {
                    println!("  weapons: {reskins} reskinned, {new} new");
                }
                if !f.spawn_swap.is_empty() {
                    let swaps: Vec<String> = f
                        .spawn_swap
                        .iter()
                        .map(|(a, b)| format!("{a} -> {b}"))
                        .collect();
                    println!("  swapped weapons: {}", swaps.join(", "));
                }
                if !f.classes.is_empty() {
                    let names: Vec<&str> = f.classes.keys().map(|s| s.as_str()).collect();
                    println!("  classes: {}", names.join(", "));
                }
                let voice_files: usize = f.voices.iter().map(|v| v.exact.len()).sum();
                if voice_files > 0 {
                    println!("  voice files: {voice_files}");
                }
                if !f.vehicles.is_empty() {
                    let names: Vec<String> = f
                        .vehicles
                        .iter()
                        .map(|v| match &v.name {
                            Some(n) => format!("{} as {n}", v.tag),
                            None => v.tag.clone(),
                        })
                        .collect();
                    println!("  vehicles: {}", names.join(", "));
                }
                if !f.grenade_reskins.is_empty() {
                    println!("  grenades reskinned: {}", f.grenade_reskins.join(", "));
                }
                let traits: Vec<String> = f
                    .weapons
                    .iter()
                    .filter_map(|w| {
                        let mut t = Vec::new();
                        if let Some(k) = &w.kind {
                            t.push(format!("kind {k}"));
                        }
                        if let Some(p) = &w.replaces_pickup {
                            t.push(format!("the {p} pick-up"));
                        }
                        // Each key the weapon ends up with, as faction.toml writes it.
                        if let Ok(serde_json::Value::Object(map)) =
                            serde_json::to_value(&w.behaviour)
                        {
                            for (k, v) in map {
                                let v = match v {
                                    serde_json::Value::String(s) => s,
                                    other => other.to_string(),
                                };
                                t.push(format!("{k} {v}"));
                            }
                        }
                        (!t.is_empty()).then(|| format!("{} ({})", w.tag, t.join(", ")))
                    })
                    .collect();
                if !traits.is_empty() {
                    println!("  weapon behaviour: {}", traits.join("; "));
                }
                if let Some(r) = f.ranks.as_ref().filter(|r| !r.promotion_skill.is_empty()) {
                    let gains: Vec<String> =
                        r.promotion_skill.iter().map(|n| format!("+{n}")).collect();
                    println!("  promotion skill: {}", gains.join(", "));
                }
                if let Some(i) = &f.intro {
                    let mut parts = Vec::new();
                    if let Some(d) = &i.date {
                        parts.push(format!("date \"{d}\""));
                    }
                    if i.unit.is_some() {
                        parts.push("unit".to_string());
                    }
                    if !i.lines.is_empty() {
                        parts.push(format!("{} line(s)", i.lines.len()));
                    }
                    println!("  intro: {}", parts.join(", "));
                }
                if !f.text.is_empty() {
                    println!("  game strings: {}", f.text.len());
                }
                if let Some(o) = &report.other {
                    println!();
                    // Written as [[faction]] blocks, or as the older [allied] or [axis] table.
                    let blocks =
                        std::fs::read_to_string(dir.join(qm_schema::faction::FACTION_FILE))
                            .is_ok_and(|t| {
                                t.lines().any(|l| l.trim_start().starts_with("[[faction]]"))
                            });
                    let place = if blocks {
                        "the second [[faction]] block".to_string()
                    } else {
                        format!("[{}] in the file", o.replaces.as_str())
                    };
                    println!(
                        "{} ({}) also replaces the {} ({place}).",
                        o.name,
                        o.side_id,
                        o.replaces.label()
                    );
                    for (tag, frames) in o.frames.iter().filter(|(_, fr)| !fr.is_empty()) {
                        println!("  unit art for '{tag}': {} frames", frames.len());
                    }
                    print_looks(o);
                    if !o.spawn_swap.is_empty() {
                        let swaps: Vec<String> = o
                            .spawn_swap
                            .iter()
                            .map(|(a, b)| format!("{a} -> {b}"))
                            .collect();
                        println!("  swapped weapons: {}", swaps.join(", "));
                    }
                    if !o.classes.is_empty() {
                        let names: Vec<&str> = o.classes.keys().map(|s| s.as_str()).collect();
                        println!("  classes: {}", names.join(", "));
                    }
                    let voice_files: usize = o.voices.iter().map(|v| v.exact.len()).sum();
                    if voice_files > 0 {
                        println!("  voice lines: {voice_files}");
                    }
                    if !o.vehicles.is_empty() {
                        let tags: Vec<&str> = o.vehicles.iter().map(|v| v.tag.as_str()).collect();
                        println!("  vehicles: {}", tags.join(", "));
                    }
                    if o.names.is_some() {
                        println!("  names: its own");
                    }
                    if o.ranks.is_some() {
                        println!("  ranks: its own");
                    }
                    println!(
                        "  weapons, ordnance, images, sounds and text: shared with the other side"
                    );
                }
                println!("\nPASSED");
            }
            None => println!(
                "\nFAILED: fix the errors above; QuarterMaster won't load this faction until then."
            ),
        }
    }
    if report.has_errors() {
        Err("faction check failed".to_string())
    } else {
        Ok(())
    }
}

fn cmd_register_protocols() -> Result<(), String> {
    let registered = register_windows_protocols()?;
    println!("Registered Windows URL & File Associations in HKCU\\Software\\Classes:");
    for r in registered {
        println!("  {r}");
    }
    Ok(())
}

fn cmd_watch(paths: &QuarterMasterPaths, args: &[String]) -> Result<(), String> {
    let once = args.iter().any(|a| a == "--once");
    let relaunch = args.iter().any(|a| a == "--relaunch");
    println!("[QM Watch] Monitoring workspace mods directory for changes...");
    let mut last_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    if once {
        let res = paths.poll_dev_watch_changes(last_ms.saturating_sub(1000));
        println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
        return Ok(());
    }

    let mut game = relaunch.then(|| WatchedGame::new(new_service(paths)));
    loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(game) = game.as_mut() {
            game.follow();
        }
        let res = paths.poll_dev_watch_changes(last_ms);
        if let Some(now_ms) = res["now_epoch_ms"].as_u64() {
            last_ms = now_ms;
        }
        if res["changed"].as_bool() == Some(true) {
            println!("[QM Watch] Change detected: {:?}", res["changed_files"]);
            let _ = cmd_validate(paths, &[]);
            if let Some(game) = game.as_mut() {
                let settings = paths.load_settings();
                match game.start_again(&settings.active_profile_id, &close_game) {
                    Ok(note) => println!("[QM Watch] {note}"),
                    Err(e) => eprintln!("[QM Watch] Relaunch failed: {e}"),
                }
            }
        }
    }
}

/// The game `qm watch --relaunch` starts: it closes only one it started itself.
struct WatchedGame {
    svc: Service,
    /// Started, but Steam has not shown its process yet.
    starting: bool,
    /// The process of the game it started, while that runs.
    pid: Option<u32>,
}

impl WatchedGame {
    fn new(svc: Service) -> Self {
        WatchedGame {
            svc,
            starting: false,
            pid: None,
        }
    }

    /// Takes in how the game it started is doing, and returns the stage.
    fn follow(&mut self) -> GameStage {
        let stage = self.svc.game_status().stage;
        self.note(&stage);
        stage
    }

    fn note(&mut self, stage: &GameStage) {
        match stage {
            GameStage::Running { pid } if self.starting => {
                self.pid = Some(*pid);
                self.starting = false;
            }
            GameStage::Running { pid } if self.pid == Some(*pid) => {}
            GameStage::Deploying | GameStage::WaitingForSteam => {}
            _ => {
                self.pid = None;
                self.starting = false;
            }
        }
    }

    /// Waits up to two minutes until `done` says so of the stage.
    fn wait(&mut self, done: impl Fn(&Self, &GameStage) -> bool) -> Result<GameStage, String> {
        for _ in 0..480 {
            let stage = self.follow();
            if done(self, &stage) {
                return Ok(stage);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err("The game did not answer in time.".to_string())
    }

    /// Starts the game, after closing the one started before with `close`. A game started any
    /// other way is left alone.
    fn start_again(
        &mut self,
        profile_id: &str,
        close: &dyn Fn(u32),
    ) -> Result<&'static str, String> {
        let stage = self.wait(|me, _| !me.starting)?;
        if let GameStage::Running { pid } = stage {
            if self.pid != Some(pid) {
                return Ok("The game that runs was not started by qm watch, so it is left alone. Close it, and the next save starts the game.");
            }
            println!("[QM Watch] Closing the game to start it again.");
            close(pid);
        }
        self.wait(|_, stage| matches!(stage, GameStage::Idle | GameStage::Failed { .. }))?;
        let stage = start_launch(&self.svc, profile_id, None, false)?;
        self.starting = true;
        self.note(&stage);
        Ok("The game starts with the changes.")
    }
}

/// Closes the game as its window's close button does, so it saves; after ten seconds by force.
fn close_game(pid: u32) {
    use qm_service::process::ProcessProbe;
    let runs = || Win32Probe.find_game() == Some(pid);
    for force in [false, true] {
        if !runs() {
            return;
        }
        let mut kill = std::process::Command::new("taskkill");
        kill.args(["/PID", &pid.to_string()]);
        if force {
            kill.arg("/F");
        }
        let _ = kill.stdout(std::process::Stdio::null()).status();
        for _ in 0..40 {
            if !runs() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
}

/// A faction's unit variants and class looks, for `qm faction check`.
fn print_looks(f: &qm_schema::faction::ResolvedFaction) {
    for ua in &f.unit_art {
        let ids: Vec<&str> = ua.variants.iter().map(|v| v.id.as_str()).collect();
        println!(
            "  variants of {}: {} (drawn on {})",
            ua.unit,
            ids.join(", "),
            ua.tags.join(", ")
        );
    }
    if !f.class_looks.is_empty() {
        let names: Vec<String> = f
            .class_looks
            .keys()
            .map(|c| match f.class_look_units.get(c) {
                Some(tags) => format!("{c} (on {})", tags.join(", ")),
                None => c.clone(),
            })
            .collect();
        println!("  class looks: {}", names.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile link is acted on only after a clear yes, and what it shows of the link's
    /// own text has no control characters.
    #[test]
    fn a_profile_link_needs_a_clear_yes() {
        for yes in ["y", "Y", " yes \r\n", "YES"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "\n", "n", "no", "yep", "y es", "1"] {
            assert!(!is_yes(no), "{no:?}");
        }
        assert_eq!(shown("Pack\u{1b}[2J\r\nName", 64), "Pack[2JName");
        assert_eq!(shown("abcdef", 3), "abc...");
    }

    /// An empty folder of its own under the temp folder.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("qm-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `qm validate --mod-dir` orders the mods of the folder it checks, a zip's too.
    #[test]
    fn validate_orders_the_mods_of_the_folder() {
        let dir = temp_dir("order");
        for (id, more) in [
            ("addon", r#", "load_priority": 10, "relationships": {"requires": {"base": ">=2.0.0"}}"#),
            ("base", r#", "load_priority": 80"#),
        ] {
            let m = dir.join(id);
            std::fs::create_dir_all(&m).unwrap();
            let json = format!(r#"{{"id": "{id}", "name": "{id}", "version": "1.0.0"{more}}}"#);
            std::fs::write(m.join("mod.json"), json).unwrap();
            let copy = "[manifest]\nversion = \"1.0.0\"\n\n[[copy]]\ntarget = \"main.lua\"\nposition = \"append\"\npayload = \"-- x\"\n";
            std::fs::write(m.join("qm.toml"), copy).unwrap();
        }
        let order = load_order_of(&PatchTable::load_strict(&dir).unwrap(), "1.0");
        let ids: Vec<&str> = order.ordered_mods.iter().map(|m| m.mod_id.as_str()).collect();
        assert_eq!(ids, ["base", "addon"]);
        assert!(
            order.diagnostics.iter().any(|d| d.kind == "version_mismatch"),
            "{:?}",
            order.diagnostics
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `qm watch --relaunch` closes the game it started and starts it again; a game started any
    /// other way is left alone.
    #[test]
    fn relaunch_closes_only_the_game_it_started() {
        use qm_service::testing::FakeProbe;
        let dir = temp_dir("relaunch");
        let game = dir.join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("mnb.exe"), b"MZ").unwrap();
        let paths = QuarterMasterPaths::resolve(Some(&dir.join("data")));
        paths.ensure_directories();
        let mut settings = paths.load_settings();
        settings.game_exe_path = Some(game.join("mnb.exe"));
        settings.default_launch_method = LaunchMethod::DirectExe;
        paths.save_settings(&settings).unwrap();
        let probe = Arc::new(FakeProbe::new());
        let svc = Service::new(paths, Arc::new(NullSink), probe.clone());
        let mut watched = WatchedGame::new(svc);
        let closed = std::cell::RefCell::new(Vec::new());
        let close = |pid: u32| {
            closed.borrow_mut().push(pid);
            probe.exit(pid);
        };

        // Someone else's game.
        probe.set_running(Some(7));
        let said = watched.start_again(&settings.active_profile_id, &close).unwrap();
        assert!(said.contains("left alone"), "{said}");
        assert!(closed.borrow().is_empty());
        probe.exit(7);
        let over = |s: &GameStage| matches!(s, GameStage::Idle | GameStage::Failed { .. });
        watched.wait(|_, s| over(s)).unwrap();

        // Its own: started, then closed and started again.
        for started in 1..=2 {
            let said = watched.start_again(&settings.active_profile_id, &close).unwrap();
            assert!(said.contains("with the changes"), "{said}");
            assert!(watched.pid.is_some());
            assert_eq!(closed.borrow().len(), started - 1);
        }

        // Closed by hand, and another one opened: not its own any more.
        probe.exit(watched.pid.unwrap());
        watched.wait(|_, s| over(s)).unwrap();
        probe.set_running(Some(9));
        let said = watched.start_again(&settings.active_profile_id, &close).unwrap();
        assert!(said.contains("left alone"), "{said}");
        assert_eq!(closed.borrow().len(), 1);
        probe.exit(9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn conflict(
        severity: &str,
        suggestions: Vec<ConflictResolutionSuggestion>,
    ) -> DetectedConflict {
        DetectedConflict {
            id: format!("{severity}-1"),
            severity: severity.into(),
            kind: "k".into(),
            target_file: "main.lua".into(),
            mod_a_id: "a".into(),
            mod_b_id: None,
            patch_a_id: "a:p".into(),
            patch_b_id: None,
            description: format!("a {severity} finding"),
            suggestions,
            consumer: None,
            sites_lost: None,
            same_line: None,
        }
    }

    #[test]
    fn info_notes_are_listed_apart_and_keep_the_no_errors_line() {
        let text = conflicts_text(&[conflict("info", Vec::new()), conflict("info", Vec::new())]);
        assert!(
            text.contains("Zero broken anchors or errors detected"),
            "{text}"
        );
        assert!(text.contains("Notes (2):"), "{text}");
        assert!(!text.contains("Detected Conflicts"), "{text}");

        let text = conflicts_text(&[
            conflict("warning", Vec::new()),
            conflict("info", Vec::new()),
        ]);
        assert!(
            text.contains("Detected Conflicts & 3-Tier Resolutions (1):"),
            "{text}"
        );
        assert!(
            text.contains("[WARNING] main.lua — a warning finding"),
            "{text}"
        );
        assert!(
            text.contains("Notes (1):\n  [INFO] main.lua — a info finding"),
            "{text}"
        );
        assert!(!text.contains("Zero broken anchors"), "{text}");
    }

    #[test]
    fn launch_vanilla_starts_without_mods_by_any_method() {
        let args = |list: &[&str]| {
            let list: Vec<String> = list.iter().map(|a| a.to_string()).collect();
            launch_args("main".into(), &list)
        };
        assert_eq!(args(&[]), ("main".into(), None, false));
        assert_eq!(args(&["--vanilla"]), ("main".into(), None, true));
        assert_eq!(
            args(&["--vanilla", "--profile", "b", "--steam"]),
            ("b".into(), Some(LaunchMethod::SteamUrl), true)
        );
    }

    #[test]
    fn separate_edits_is_offered_in_the_launcher() {
        let apply_as = ConflictResolutionSuggestion::ApplyAs {
            patch_id: "a:p".into(),
            mod_id: "a".into(),
            explanation: "Run it as separate edits.".into(),
        };
        let text = conflicts_text(&[conflict("warning", vec![apply_as])]);
        assert!(
            text.contains("-> [Separate Edits, in the launcher] Run it as separate edits."),
            "{text}"
        );
        assert!(!text.contains("not available yet"), "{text}");
    }
}
