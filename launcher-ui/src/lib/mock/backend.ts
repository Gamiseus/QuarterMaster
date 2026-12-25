import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emitMock } from "../events";
import { catalogFixture } from "./catalog";
import { mods as fixtureMods, profileDocs, settings, soundSwap } from "./fixtures";
import { handlers as app } from "./handlers/app";
import { handlers as diagnostics } from "./handlers/diagnostics";
import { handlers as engine, writeFromOutside } from "./handlers/engine";
import { handlers as outline } from "./handlers/outline";
import { handlers as sprites } from "./handlers/sprites";
import { handlers as structures } from "./handlers/structures";
import { handlers as maps } from "./handlers/maps";
import { handlers as studio } from "./handlers/studio";
import { handlers as templates } from "./handlers/templates";
import { handlers as release } from "./handlers/release";
import { handlers as extras } from "./handlers/extras";
import { handlers as install } from "./handlers/install";
import { handlers as mods } from "./handlers/mods";
import { handlers as profiles } from "./handlers/profiles";
import { handlers as savesHandlers } from "./handlers/saves";
import { handlers as settingsHandlers, settleLanguage } from "./handlers/settings";
import { handlers as setupHandlers } from "./handlers/setup";
import { handlers as updates } from "./handlers/updates";
import { addCompatScenario, COMPAT_MOD, seedExportClash } from "./compat";
import { releaseSuggestions, seedDriftedFixes, seedFactionOrder, seedGameUpdate, seedLegacyCopy } from "./ledger";
import { addHaltScenario, addHaltSplitScenario } from "./patchworld";
import { MOCK_OPEN_EVENT } from "../links";
import { fail, log, openRequests, restoreProfiles, state, type Handlers, type MockInit } from "./state";

export type { MockInit, MockLog } from "./state";

const all = new Map<string, Handlers[string]>(
  [app, settingsHandlers, setupHandlers, profiles, savesHandlers, mods, install, updates, diagnostics, extras, engine, outline, studio, sprites, structures, maps, templates, release].flatMap((h) => Object.entries(h)),
);

function handle(cmd: string, args: Record<string, unknown> | undefined): unknown {
  const handler = all.get(cmd);
  // Like real IPC, handlers get a copy: never the caller's (possibly reactive) objects.
  if (handler) return handler(args ? (JSON.parse(JSON.stringify(args)) as Record<string, unknown>) : {});
  if (cmd.startsWith("plugin:window|")) return null;
  return fail("internal", `Mock backend has no handler for ${cmd}.`);
}

/** Applies `window.__qmMockInit`, set by e2e specs before the app loads. */
function applyInit(): void {
  // `?mockInit={"spriteMods":true}` sets it by hand in the mock dev server.
  const fromUrl = new URLSearchParams(window.location.search).get("mockInit");
  const init: MockInit = window.__qmMockInit ?? (fromUrl ? (JSON.parse(fromUrl) as MockInit) : {});
  state.init = { ...init, dialog: init.dialog ? [...init.dialog] : undefined };
  settleLanguage();
  if (init.noWorkspace) settings.workspace_mods_dir = null;
  if (init.firstRun) {
    settings.first_run_completed = false;
    settings.workspace_mods_dir = null;
  }
  if (init.newerInstalled) {
    const hud = fixtureMods.find((m) => m.id === "tactical-hud");
    if (hud) hud.version = "2.1.0";
  }
  if (init.hudCompassSkipped) {
    const { all = null, old = null } = init.hudCompassSkipped;
    const hud = catalogFixture.find((c) => c.manifest.id === "hud-compass");
    for (const v of hud?.entry.versions ?? []) v.skipped = all ?? (v.version === "1.3.0" ? old : null);
  }
  if (init.twoVersions) {
    const gcore = fixtureMods.find((m) => m.id === "gcore");
    if (gcore) gcore.installed_versions = [gcore.version, "1.0.0"];
  }
  // Profiles saved by `?mockPersist=1` already carry the starting state.
  const restored = restoreProfiles();
  const active = restored ? undefined : profileDocs[settings.active_profile_id];
  if (active && init.stackingUnseen) {
    active.stacking = null;
    active.notices_seen = [];
  }
  if (active && init.driftedFix) seedDriftedFixes(active);
  if (active && init.gameUpdated) seedGameUpdate(active);
  if (active && init.factionOrder) seedFactionOrder(active);
  if (active && init.legacyCopy) seedLegacyCopy(active);
  if (active && init.exportClash) seedExportClash(active);
  if (active && init.failureChain) active.disabled_patches = [...new Set([...(active.disabled_patches ?? []), "hud-minimap"])];
  if (init.regionConflict) addHaltScenario();
  if (init.haltSplit) addHaltSplitScenario();
  if (init.compatMod && addCompatScenario() && !restored) {
    profileDocs.default.enabled_mods.push(COMPAT_MOD);
    profileDocs.default.mod_priorities = { ...profileDocs.default.mod_priorities, [COMPAT_MOD]: 70 };
  }
  for (let i = 0; active && i < (init.many ?? 0); i++) {
    const id = `extra-${i}`;
    const words = ["Field", "Winter", "Heavy", "Better", "Old", "Quiet", "Second"];
    fixtureMods.push({ ...fixtureMods[2], id, name: `${words[i % 7]} ${["Guns", "Uniforms", "Weather", "Sounds", "Maps"][i % 5]} ${i + 1}`, enabled: i % 4 !== 0, load_priority: 100 + i, patch_count: 1 + (i % 9) });
    active.mod_priorities = { ...active.mod_priorities, [id]: 100 + i };
    if (i % 4 !== 0) active.enabled_mods.push(id);
    if (i % 25 === 0) active.separators?.push({ id: `sep-${id}`, title: `Group ${i / 25 + 1}`, color: `sep-${(i / 25) % 8 + 1}`, insert_before_mod_id: id });
  }
  if (init.appearance) Object.assign(settings, init.appearance);
  if (init.open) openRequests.push(...init.open);
  if (init.assetMod && !fixtureMods.some((m) => m.id === soundSwap.id)) {
    fixtureMods.push(soundSwap);
    if (!restored) profileDocs.default.enabled_mods.push(soundSwap.id);
  }
}

/** Answers commands with fixture data and exposes `window.__qmMockEmit`. */
export function installMockBackend(): void {
  applyInit();
  mockWindows("main");
  // Round-trip through JSON like real IPC, so callers never share fixture objects.
  const copy = (result: unknown): unknown => (result === undefined ? null : JSON.parse(JSON.stringify(result)));
  mockIPC((cmd, args) => {
    const result = handle(cmd, args as Record<string, unknown> | undefined);
    return result instanceof Promise ? result.then(copy) : copy(result);
  });
  window.__qmMockEmit = emitMock;
  window.__qmMockLog = log;
  window.__qmMockReleaseSuggestions = releaseSuggestions;
  window.__qmMockEngineWrite = writeFromOutside;
  window.__qmMockOpen = (requests) => {
    openRequests.push(...requests);
    window.dispatchEvent(new Event(MOCK_OPEN_EVENT));
  };
}
