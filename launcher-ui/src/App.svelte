<script lang="ts">
  import { Tooltip } from "bits-ui";
  import { untrack } from "svelte";
  import BlockingBanner from "./components/BlockingBanner.svelte";
  import GameRunningBanner from "./components/GameRunningBanner.svelte";
  import PreLaunchDialog from "./components/PreLaunchDialog.svelte";
  import PutBackDialog from "./components/PutBackDialog.svelte";
  import ConflictResolver from "./screens/mods/patches/ConflictResolver.svelte";
  import PatchSwitchDialog from "./screens/mods/patches/PatchSwitchDialog.svelte";
  import JournalUndoDialog from "./screens/mods/patches/JournalUndoDialog.svelte";
  import LaunchProblems from "./components/LaunchProblems.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import AddMods from "./screens/mods/install/AddMods.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import Toasts from "./components/Toasts.svelte";
  import { connectStores, loadStores } from "./lib/stores";
  import { app } from "./lib/stores/app.svelte";
  import { installs } from "./lib/stores/installs.svelte";
  import { updates } from "./lib/stores/updates.svelte";
  import { openUpdates } from "./screens/mods/mods-view.svelte";
  import { showInstalled } from "./screens/mods/run-fix.svelte";
  import OnboardingDialog from "./screens/onboarding/OnboardingDialog.svelte";
  import LegacyDataDialog from "./screens/setup/LegacyDataDialog.svelte";
  import ManualInstallDialog from "./screens/setup/ManualInstallDialog.svelte";
  import ReportIssueDialog from "./components/ReportIssueDialog.svelte";
  import { languages } from "./lib/stores/languages.svelte";
  import { sidebar } from "./lib/stores/sidebar.svelte";
  import { setup } from "./lib/stores/setup.svelte";
  import DiagnosticsScreen from "./screens/diagnostics/DiagnosticsScreen.svelte";
  import ModsScreen from "./screens/mods/ModsScreen.svelte";
  import SavesScreen from "./screens/saves/SavesScreen.svelte";
  import SettingsScreen from "./screens/settings/SettingsScreen.svelte";

  const screens = {
    mods: ModsScreen,
    browse: ModsScreen,
    patches: ModsScreen,
    saves: SavesScreen,
    diagnostics: DiagnosticsScreen,
    settings: SettingsScreen,
  };
  const Current = $derived(screens[app.page]);

  $effect(() => {
    const disconnect = connectStores();
    updates.onReview = openUpdates;
    installs.onInstalled = showInstalled;
    loadStores();
    return disconnect;
  });

  // Once per start: Windows is in a language there is a pack for, and nobody was asked.
  $effect(() => {
    if (app.startupDone && app.settings?.language_missing) untrack(() => void languages.offer().catch(() => {}));
  });

  // Updates found before startup finished (or before settings loaded) are handled once both are ready.
  $effect(() => {
    if (app.startupDone && app.settings) untrack(() => updates.announce());
  });

  // Once per start: data an earlier QuarterMaster left in AppData (asked before the first-run setup).
  $effect(() => {
    if (app.startupDone) untrack(() => void setup.checkLegacy());
  });

  // A manual install in the game folder, looked for once the game is set (and again when it changes).
  const gamePath = $derived(app.startupDone && app.settings?.first_run_completed ? (app.settings.game_exe_path ?? null) : null);
  $effect(() => {
    if (gamePath !== null) untrack(() => void setup.checkManual());
  });

  // Periodic checks while automatic checking is on; a derived flag, so other settings changes keep the timer.
  const autoCheck = $derived(app.startupDone && (app.settings?.auto_check_updates ?? false));
  $effect(() => {
    if (autoCheck) return untrack(() => updates.schedule());
  });
</script>

<Tooltip.Provider delayDuration={400} skipDelayDuration={200}>
  <div class="frame">
    <TitleBar />
    <div class="body">
      <Sidebar />
      <main>
        {#if sidebar.folded}
          <div class="banners"><LaunchProblems /><BlockingBanner /><GameRunningBanner /></div>
        {/if}
        <Current />
      </main>
    </div>
    <AddMods />
    <PreLaunchDialog />
    <PutBackDialog />
    <ConflictResolver />
    <PatchSwitchDialog />
    <JournalUndoDialog />
    <LegacyDataDialog />
    <OnboardingDialog />
    <ManualInstallDialog />
    <ReportIssueDialog />
    <Toasts />
  </div>
</Tooltip.Provider>

<style>
  .frame {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  /* While the left pane is folded, what it says under Launch stands here. */
  .banners {
    flex: none;
    padding: 0 var(--qm-space-4) var(--qm-space-2);
    background: var(--qm-panel);
  }

  .banners:not(:has(*)) {
    display: none;
  }

  /* The window is the frame: main never scrolls; each screen fills it and scrolls inside its own regions. */
  main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
</style>
