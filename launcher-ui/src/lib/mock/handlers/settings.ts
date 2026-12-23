import type { DetectedPaths, LanguageInfo, SettingsPatch, SettingsView } from "../../bindings";
import { emitMock } from "../../events";
import { isLanguageCode } from "../../i18n.svelte";
import { settings } from "../fixtures";
import { runMockJob } from "../jobs";
import { ensureNotRunning, fail, log, state, type Handlers } from "../state";

/** The packs in `languages/` at the repository root, so a translation shows in the mock build. */
const META = import.meta.glob<{ default: { code: string; name: string; english_name: string; version: string; authors: string[]; note?: string } }>(
  ["../../../../../languages/*/language.json", "!../../../../../languages/example/language.json"],
  { eager: true },
);
const TEXTS = import.meta.glob<string>("../../../../../languages/*/launcher.json", { query: "?raw", import: "default" });
const languages: LanguageInfo[] = Object.values(META).map(({ default: m }) => ({ ...m, note: m.note ?? "", installed: false, download: 1_700_000, update: false }));
const languageUsed = (code: string) => (languages.some((l) => l.code === code && l.installed) ? code : "en");
/** Sets what the service works out from the setting and the packs here. */
export function settleLanguage(): void {
  // Windows in Chinese, when a spec asks for it.
  const want = settings.language || (state.init.windowsChinese ? "zh-Hans" : "en");
  settings.language_used = languageUsed(want);
  settings.language_missing = languages.some((l) => l.code === want && !l.installed) ? want : null;
}

const THEMES = ["system", "dark", "light", "graphite", "black", "midnight", "paper", "desert"];

const detected: DetectedPaths = {
  game_exe_path: "C:\\Games\\Mud and Blood\\mnb.exe",
  save_dir_path: "C:\\Users\\Player\\AppData\\Roaming\\mnb",
  workspace_mods_dir: "C:\\Program Files\\QuarterMaster\\mod-workspace",
  library_dir_path: "C:\\QuarterMaster\\library",
  is_steam: true,
  game_version: "3.0.0",
};

/** Same rules as the service's `validate`. */
function validate(p: SettingsPatch): void {
  if (p.game_exe_path !== null) {
    const name = p.game_exe_path.split(/[\\/]/).pop() ?? "";
    if (name.toLowerCase() !== "mnb.exe") {
      fail("invalid_input", `Select mnb.exe from the Mud and Blood folder (${p.game_exe_path} is not it).`);
    }
  }
  if (p.theme !== null && !THEMES.includes(p.theme)) {
    fail("invalid_input", `Theme must be one of ${THEMES.join(", ")} (got "${p.theme}").`);
  }
  if (p.language !== null && p.language !== "" && !isLanguageCode(p.language)) {
    fail("invalid_input", `Language must be a language code such as de or pt-BR, or empty (got "${p.language}").`);
  }
  if (p.max_save_backups !== null && (p.max_save_backups < 1 || p.max_save_backups > 100)) {
    fail("invalid_input", "Keep between 1 and 100 save backups.");
  }
}

/** What e2e specs read back: the fields the patch set. */
function logged(p: SettingsPatch, onboarding: boolean) {
  const entry: Record<string, unknown> = { onboarding };
  for (const [k, v] of Object.entries(p)) if (v !== null) entry[k] = v;
  return entry;
}

function apply(p: SettingsPatch, onboarding: boolean): SettingsView {
  validate(p);
  if (p.game_exe_path !== null && p.game_exe_path !== settings.game_exe_path) ensureNotRunning();
  log.settingsPatches.push(logged(p, onboarding));
  for (const [k, v] of Object.entries(p)) {
    if (v !== null && k !== "clear_workspace_mods_dir") (settings as Record<string, unknown>)[k] = v;
  }
  if (p.clear_workspace_mods_dir) settings.workspace_mods_dir = null;
  settleLanguage();
  if (onboarding) settings.first_run_completed = true;
  setTimeout(() => emitMock({ type: "invalidated", scope: "settings" }), 0);
  return { ...settings };
}

export const handlers: Handlers = {
  settings_get: () => ({ ...settings }),
  languages_list: () => languages.map((l) => ({ ...l })),
  language_texts: async (args) => (await TEXTS[`../../../../../languages/${String(args.code)}/launcher.json`]?.()) ?? null,
  language_add: () => {
    const language: LanguageInfo = { code: "de", name: "Deutsch", english_name: "German", version: "1.0.0", authors: ["Your Name"], note: "", installed: true, download: 0, update: false };
    languages.push(language);
    return { language, left_out: ["game.json: \"{1#} men\" needs the same values ({1}, {2} ...) in its translation"] };
  },
  language_install: async (args) => {
    await new Promise((r) => setTimeout(r, 400));
    const l = languages.find((x) => x.code === args.code) ?? fail("not_found", "There is no language pack to download.");
    if (state.init.offline) fail("network", "The language could not be downloaded. Check your internet connection and try again.");
    l.installed = true;
    settleLanguage();
    return { ...l };
  },
  language_remove: (args) => {
    const l = languages.find((x) => x.code === args.code);
    if (l?.download) l.installed = false;
    else languages.splice(0, languages.length, ...languages.filter((x) => x !== l));
    settleLanguage();
    return null;
  },
  settings_update: (args) => apply(args.patch as SettingsPatch, false),
  paths_auto_detect: () => ({ ...detected, workspace_mods_dir: settings.workspace_mods_dir ?? detected.workspace_mods_dir }),
  onboarding_complete: (args) => apply(args.patch as SettingsPatch, true),
  workspace_sync: () => {
    if (!settings.workspace_mods_dir) fail("not_found", "The workspace mods folder is not set.");
    ensureNotRunning();
    return runMockJob("workspace_sync", "Syncing workspace mods", () => {
      emitMock({ type: "invalidated", scope: "mods" });
      return { output: "gcore, gmenu" };
    });
  },
  mod_auto_update_set: (args) => {
    const id = String(args.modId);
    const map = { ...settings.auto_update_mods };
    if (args.enabled === null || args.enabled === undefined) delete map[id];
    else map[id] = Boolean(args.enabled);
    settings.auto_update_mods = map;
    setTimeout(() => emitMock({ type: "invalidated", scope: "settings" }), 0);
    return null;
  },
};
