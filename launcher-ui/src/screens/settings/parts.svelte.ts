import { t } from "../../lib/i18n.svelte";

interface Part {
  id: string;
  label: () => string;
  /** The settings in it, each by its name on the page; `also` has more words to find it by. */
  rows: () => { label: string; also?: string }[];
}

/** The parts of the Settings page, in its order. */
export const SETTINGS_PARTS: Part[] = [
  {
    id: "paths",
    label: () => t("settings.paths_card.paths"),
    rows: () => [{ label: t("common.game_exe") }, { label: t("common.save_folder") }, { label: t("settings.paths_card.workspace_mods_folder"), also: t("settings.paths_card.sync_now") }],
  },
  {
    id: "launch",
    label: () => t("settings.launch_card.launch"),
    rows: () => [
      { label: t("settings.launch_card.start_the_game_with"), also: `${t("common.launch_steam")} ${t("common.launch_direct")}` },
      { label: t("settings.launch_card.debug_mode"), also: t("settings.launch_card.debug_help") },
      { label: t("settings.launch_card.developer_commands"), also: t("settings.launch_card.dev_help") },
    ],
  },
  {
    id: "window",
    label: () => t("settings.game_window_card.game_window"),
    rows: () => [
      { label: t("settings.game_window_card.sharp"), also: t("settings.game_window_card.sharp_help") },
      { label: t("settings.game_window_card.window_size"), also: t("settings.game_window_card.size_help") },
      { label: t("settings.game_window_card.resizable_window") },
      { label: t("settings.game_window_card.vsync"), also: t("settings.game_window_card.vsync_help") },
      { label: t("settings.game_window_card.monitor") },
    ],
  },
  {
    id: "updates",
    label: () => t("settings.updates_card.updates"),
    rows: () => [
      { label: t("settings.updates_card.check_for_updates_automatically") },
      { label: t("settings.updates_card.install_mod_updates_automatically") },
      { label: t("settings.updates_card.keep_the_old_version_when") },
    ],
  },
  {
    id: "backups",
    label: () => t("settings.backups_card.backups"),
    rows: () => [{ label: t("settings.backups_card.back_up_saves_automatically") }, { label: t("settings.backups_card.keep_auto_backups") }, { label: t("settings.backups_card.backups_folder") }],
  },
  {
    id: "folders",
    label: () => t("settings.folders_card.folders"),
    rows: () => ["data", "library", "profile", "logs", "game", "saves"].map((k) => ({ label: t(`settings.folders_card.${k}`), also: t("settings.folders_card.folders") })),
  },
  {
    id: "appearance",
    label: () => t("settings.appearance_card.title"),
    rows: () => [
      { label: t("settings.appearance_card.language") },
      { label: t("settings.appearance_card.theme"), also: ["dark", "light", "graphite", "black", "midnight", "paper", "desert"].map((k) => t(`settings.appearance_card.theme_${k}`)).join(" ") },
      { label: t("settings.appearance_card.high_contrast"), also: t("settings.appearance_card.high_contrast_help") },
      { label: t("settings.appearance_card.colour_vision") },
      { label: t("settings.appearance_card.text_size"), also: t("settings.appearance_card.text_size_help") },
    ],
  },
  { id: "about", label: () => t("settings.about_card.about"), rows: () => [] },
];

/** The part the page scrolls to on its next render, and the setting in it by name; cleared then. */
export const settingsView = $state({ show: null as { part: string; row?: string } | null });
