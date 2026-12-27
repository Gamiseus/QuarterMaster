import type {
  FixSuggestion,
  GameStatus,
  ImportRequest,
  IssueReportRequest,
  JobInfo,
  LaunchRequest,
  LoadOrderUpdate,
  ModProfile,
  OpenRequest,
  OrderRule,
  QmError,
  RevealKind,
  RunOutcome,
  StackMode,
  TrialRequest,
} from "../bindings";
import { emitMock } from "../events";
import { profileDocs, settings } from "./fixtures";

/** What the mock backend was asked to do; e2e specs read it through `window.__qmMockLog`. */
export interface MockLog {
  lastLoadOrderSet: LoadOrderUpdate | null;
  launches: LaunchRequest[];
  imports: ImportRequest[];
  uninstalls: string[];
  updateInstalls: string[];
  /** `install`, `apply` and `rollback` of QuarterMaster's own update, in order. */
  launcherUpdates: string[];
  catalogInstalls: string[];
  /** Modpack exports: the profile and whether every mod's files were asked for. */
  modpackExports: { profile: string; allFiles: boolean }[];
  reveals: RevealKind[];
  /** Dossier exports: the slot name and the text, as the save dialog would have written it. */
  dossierExports: { slotName: string; text: string }[];
  /** How many explicit update checks ran (Check now, the 6-hour timer). */
  updateChecks: number;
  /** Settings and onboarding patches. */
  settingsPatches: Record<string, unknown>[];
  /** Glue patches created and order rules set (patch tools). */
  glueCreates: string[];
  orderRules: OrderRule[];
  /** Stacking modes set and one-time notices dismissed. */
  stackingSets: StackMode[];
  noticeDismissals: string[];
  /** Fix ledger writes, as "create:<kind>:<patch>", "undo:<id>", "pause:<id>", ... */
  fixes: string[];
  /** Compatibility patch exports (Task 19). */
  compatExports: string[];
  /** Test runs started from "Find the cause" (D68). */
  trials: TrialRequest[];
  /** Manual installs imported, AppData moves and restarts asked for. */
  manualImports: number;
  legacyMoves: number;
  restarts: number;
  /** Reports made with "Report a problem". */
  issueReports: IssueReportRequest[];
  /** QM Engine folders opened in Explorer. */
  engineReveals: string[];
  /** Mods made from a template and examples added, as "<template>:<folder>". */
  templateCreates: string[];
  templateAdds: string[];
  /** https links opened in the browser. */
  openedUrls: string[];
}

/** Set by e2e specs (via an init script) before the app loads to steer the mock backend. */
export interface MockInit {
  /** Links or modpack files the launcher was started with. */
  open?: OpenRequest[];
  firstRun?: boolean;
  /** Windows is in Simplified Chinese. */
  windowsChinese?: boolean;
  /** Downloads of language packs fail. */
  offline?: boolean;
  /** Answers for `paths_pick`, used in order; `null` is a cancelled dialog. */
  dialog?: (string | null)[];
  restore?: "ok" | "integrity";
  /** The last launch ran without the profile's mods and nobody has said whether the save goes back. */
  putBack?: boolean;
  /** Adds SoundSwap, an asset-only mod, to the library and the active profile. */
  assetMod?: boolean;
  /** The asset ledger lists overlaps: two sound mods and a faction on the same files. */
  assetOverlaps?: boolean;
  /** Two enabled factions replace the Allies, so the faction picker shows. */
  twoFactions?: boolean;
  /** The Ironman slot's save holds values from two mods no profile loads any more. */
  saveLeftover?: boolean;
  /** The Main Campaign save holds QM.Save data of two mods, one of them in no profile. */
  modSave?: boolean;
  /** The code checks flagged names, so a diagnostic test run has names to suggest. */
  traceSuggestions?: boolean;
  /** Starting health report: left modded with a foreign DLL, or a mismatched QuarterMaster DLL. */
  health?: "healthy" | "modded" | "mismatch" | "attention";
  /** The active profile's run log holds one finished run with this outcome (D67). None by default. */
  lastRun?: RunOutcome;
  /** A fix, patch or mod id: a test run crashes unless it leaves this out (the search's seeded cause, D68). */
  bisectCulprit?: string;
  /** How long a test run plays before the game closes, in ms (default 600). */
  trialMs?: number;
  /** Starting appearance settings (colour vision, contrast, text size). */
  appearance?: { color_vision?: string; high_contrast?: boolean; text_scale?: number };
  /** The active profile is from before stacking: no mode set and the stacking notice unseen (D3). */
  stackingUnseen?: boolean;
  /** The newer line rules change the active profile's game text and it has no answer yet: the notice shows (D51). */
  lineRulesUnseen?: boolean;
  /** The active profile has a Disable fix whose patch its mod changed since (Needs review), and a working order fix. */
  driftedFix?: boolean;
  /** The active profile has an adjusted copy of Vehicle init from before copies ran as their base mod (D58). */
  legacyCopy?: boolean;
  /** The working order fix was saved as a compatibility patch and a newer rule for its patch made since (D71). */
  exportClash?: boolean;
  /** Adds GCore's Clear pathfinding on Halt, which takes the line AI Tweaks' Halt reset needs (region options, §9.2). */
  regionConflict?: boolean;
  /** Adds the Halt split of §10.1: GCore's line splits AI Tweaks' Clear path on Halt, which then runs as separate edits. */
  haltSplit?: boolean;
  /** Minimap is turned off, so Compass, which anchors on Minimap's code, fails under it (G10). */
  failureChain?: boolean;
  /** Adds AI Compat, a compatibility mod with one applied and one ignored override (§11.7). */
  compatMod?: boolean;
  /** "Save as compatibility patch" finds that the game code would change (the export is refused). */
  exportDiffers?: boolean;
  /** A preview of an Anchor fix with a rung on the line that reads this stops its file from compiling (§11.7). */
  breaksOn?: string;
  /** Suggested fixes the Fixes view lists (§9.1); none by default. */
  suggestions?: FixSuggestion[];
  /** The suggestions stay pending until `window.__qmMockReleaseSuggestions()` (tests that must not race a timer). */
  suggestionsHeld?: boolean;
  /** The active profile has a Disable fix made before a game update changed its file, so it needs review (D74). */
  gameUpdated?: boolean;
  /**
   * Vehicle Pack (Red Army) and AI Tweaks (Blue Army) each replace the allied side, and a load order
   * fix gave Vehicle Pack the higher priority, so Red Army runs. Previews list faction switches (D73).
   */
  factionOrder?: boolean;
  /** The backups folder holds two copies of unlinked `Mods` folders. */
  leftovers?: boolean;
  /** The simulation reports two conflicts no file lists (a replaced module, a shared variable). */
  unlistedConflicts?: boolean;
  /** GCore has an older version installed beside the newest. */
  twoVersions?: boolean;
  /** Tactical HUD installed at 2.1.0, newer than the catalog's 2.0.1. */
  newerInstalled?: boolean;
  /** Browse as one QuarterMaster sees it: `all` is why it loads no version of HUD Compass, else `old` why not 1.3.0. */
  hudCompassSkipped?: { all?: string; old?: string };
  /** A newer QuarterMaster (9.9.0) is out. */
  launcherUpdate?: boolean;
  /** The game folder holds a manual install: three mods, one unreadable folder and an old winmm.dll. */
  manualInstall?: boolean;
  /** An earlier QuarterMaster left its data in AppData. */
  legacyData?: boolean;
  /** The game's Lua was not found, so QM Engine does not check Lua. */
  engineNoLua?: boolean;
  /** No workspace mods folder is set (the first-run state has none either). */
  noWorkspace?: boolean;
  /** The game's files are not read yet, so the Patch Studio has no game file to show. */
  studioNoGame?: boolean;
  /** Field Radio is off in the active profile, so QM Engine's test is blocked. */
  testOff?: boolean;
  /** The Release helper's check fails, so nothing is packed. */
  packFails?: boolean;
  /** Adds this many mods to the active profile, a group for every 25: how the lists do with a long one. */
  many?: number;
  /** Adds New Uniforms, a workspace mod with images for the sprite line-up, and Red Army, a faction with one. */
  spriteMods?: boolean;
}

declare global {
  interface Window {
    __qmMockLog?: MockLog;
    __qmMockInit?: MockInit;
    __qmMockReleaseSuggestions?: () => void;
  }
}

export const log: MockLog = { lastLoadOrderSet: null, launches: [], imports: [], uninstalls: [], updateInstalls: [], launcherUpdates: [], catalogInstalls: [], modpackExports: [], reveals: [], dossierExports: [], updateChecks: 0, settingsPatches: [], glueCreates: [], orderRules: [], stackingSets: [], noticeDismissals: [], fixes: [], compatExports: [], trials: [], manualImports: 0, legacyMoves: 0, restarts: 0, issueReports: [], engineReveals: [], templateCreates: [], templateAdds: [], openedUrls: [] };

/** Links and modpack files not yet taken by the window (`open_requests_take`). */
export const openRequests: OpenRequest[] = [];

/** Running mock jobs, as `jobs_list` reports them. */
export const jobs: JobInfo[] = [];

/** Mutable mock backend state shared by every handler module. */
export const state: { game: GameStatus; init: MockInit; simulating: boolean } = {
  game: { stage: { stage: "idle" }, profile_id: null, is_modded: false },
  init: {},
  /** A profile write cleared the simulation and the new one has not landed (`simulation_get` is loading). */
  simulating: false,
};

/** How long the mock's simulation runs after a profile write. */
const SIMULATION_MS = 40;
let simulationTimer: ReturnType<typeof setTimeout> | null = null;

export function fail(kind: QmError["kind"], message: string): never {
  const error: QmError = { kind, message, details: null };
  throw error;
}

export function setGame(status: GameStatus): void {
  state.game = status;
  emitMock({ type: "game_status_changed", status });
}

export function isGameBusy(): boolean {
  return state.game.stage.stage !== "idle" && state.game.stage.stage !== "failed";
}

export function ensureNotRunning(): void {
  if (isGameBusy()) fail("game_running", "The game is running. Close it to change mods.");
}

export function activeProfile(): ModProfile {
  return profileDocs[settings.active_profile_id] ?? fail("not_found", "No active profile.");
}

const PERSIST_KEY = "qm-mock-profiles";

/** With `?mockPersist=1` the profiles survive a reload (e2e of undo after a restart). */
export function persisting(): boolean {
  try {
    return new URLSearchParams(window.location.search).get("mockPersist") === "1";
  } catch {
    return false;
  }
}

function persist(): void {
  if (!persisting()) return;
  try {
    sessionStorage.setItem(PERSIST_KEY, JSON.stringify(profileDocs));
  } catch {
    // Storage blocked or full: the mock just forgets on reload.
  }
}

/** Loads the saved profiles; true when there were some. */
export function restoreProfiles(): boolean {
  if (!persisting()) return false;
  try {
    const raw = sessionStorage.getItem(PERSIST_KEY);
    if (!raw) return false;
    const saved = JSON.parse(raw) as Record<string, ModProfile>;
    for (const k of Object.keys(profileDocs)) delete profileDocs[k];
    Object.assign(profileDocs, saved);
    return true;
  } catch {
    return false;
  }
}

/**
 * Mirrors the service: a profile write invalidates profiles, load order and mod rows, and clears
 * the simulation; `simulation_get` is loading until the new one lands with another load order
 * event, so the UI's refresh path runs as it does with the real backend.
 */
export function profileChanged(profile: ModProfile): void {
  profile.updated_at = new Date().toISOString();
  persist();
  state.simulating = true;
  setTimeout(() => {
    emitMock({ type: "invalidated", scope: "profiles" });
    emitMock({ type: "invalidated", scope: "load_order" });
    emitMock({ type: "invalidated", scope: "mods" });
  }, 0);
  if (simulationTimer !== null) clearTimeout(simulationTimer);
  simulationTimer = setTimeout(() => {
    simulationTimer = null;
    state.simulating = false;
    emitMock({ type: "invalidated", scope: "load_order" });
  }, SIMULATION_MS);
}

/** Handler maps: command name to handler (args are the raw IPC payload); each `handlers/*` module exports one. */
export type Handlers = Record<string, (args: any) => unknown>;
