import type { AppInfo, SettingsView } from "../../src/lib/bindings";

export function settingsView(overrides: Partial<SettingsView> = {}): SettingsView {
  return {
    game_exe_path: "C:\\Games\\Mud and Blood\\mnb.exe",
    save_dir_path: "C:\\Users\\me\\AppData\\Roaming\\mnb",
    workspace_mods_dir: null,
    theme: "system",
    default_launch_method: "steam_url",
    opt_in_prereleases: false,
    auto_backup_saves: true,
    max_save_backups: 10,
    disable_console_on_launch: false,
    debug_mode: false,
    dev_commands: false,
    first_run_completed: true,
    active_profile_id: "default",
    active_save_profile_id: "default",
    portable_mode: false,
    auto_update_mods: {},
    last_known_exe_sha256: null,
    auto_check_updates: true,
    auto_install_updates: false,
    keep_old_mod_versions: false,
    color_vision: "standard",
    high_contrast: false,
    text_scale: 1,
    language: "",
    language_used: "en",
    language_missing: null,
    mod_colors: {},
    window: { vsync: null, resizable: null, width: null, height: null, borderless: null, display: null, fullscreen: null, fullscreen_type: null, sharp: null },
    mods_source: "library",
    workspace_mode: false,
    ...overrides,
  };
}

export const appInfo: AppInfo = {
  version: "1.0.0-test",
  data_dir: "C:\\QuarterMaster",
  is_portable: true,
  game: { status: "ready", data: { version: "3.0.0", exe_sha256: "0".repeat(64), lua_file_count: 412 } },
};
