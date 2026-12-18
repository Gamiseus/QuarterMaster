<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Panel, StencilHeading } from "../../components/ui";
  import type { PathKey } from "../../lib/settings/form";
  import { app } from "../../lib/stores/app.svelte";
  import { installs } from "../../lib/stores/installs.svelte";
  import PathField from "./PathField.svelte";

  /** The game and save folders can be found automatically; a modder's workspace never is. */
  const DETECTED: { key: Exclude<PathKey, "workspace_mods_dir">; label: string; kind: "exe" | "dir" }[] = $derived([
    { key: "game_exe_path", label: t("common.game_exe"), kind: "exe" },
    { key: "save_dir_path", label: t("common.save_folder"), kind: "dir" },
  ]);

  let syncing = $state(false);
  let dumping = $state(false);
  const workspace = $derived(app.settings?.workspace_mods_dir ?? null);
  /** The launcher is running on the workspace's mods: the folder cannot change under it. */
  const workspaceMode = $derived(app.settings?.workspace_mode ?? false);

  async function dump() {
    dumping = true;
    try {
      await app.dumpGame();
    } catch {
      // call() or jobs.track already reported it.
    } finally {
      dumping = false;
    }
  }
  const syncBlocked = $derived(installs.blockReason());

  // A game change while the game runs is refused by the backend; call() shows the banner.
  function save(key: PathKey, path: string) {
    app.updateSettings({ [key]: path }).catch(() => {});
  }

  async function detect(key: PathKey): Promise<string | null> {
    return (await app.autoDetect())[key];
  }

  async function sync() {
    syncing = true;
    try {
      await app.syncWorkspace();
    } catch {
      // call() or jobs.track already reported it.
    } finally {
      syncing = false;
    }
  }
</script>

<Panel class="settings-card">
  <StencilHeading level={2}>{t("settings.paths_card.paths")}</StencilHeading>
  <div class="paths">
    {#each DETECTED as f (f.key)}
      <PathField
        label={f.label}
        kind={f.kind}
        value={app.settings?.[f.key] ?? null}
        disabled={!app.startupDone}
        onchange={(p) => save(f.key, p)}
        detect={() => detect(f.key)}
      />
    {/each}
    <PathField
      label={t("settings.paths_card.workspace_mods_folder")}
      kind="dir"
      value={workspace}
      disabled={!app.startupDone || workspaceMode}
      onchange={(p) => save("workspace_mods_dir", p)}
    >
      {#snippet actions()}
        <Button
          size="sm"
          variant="ghost"
          disabled={!app.startupDone || workspace === null || workspaceMode}
          onclick={() => app.updateSettings({ clear_workspace_mods_dir: true }).catch(() => {})}
        >
          {t("common.clear")}
        </Button>
        <Button size="sm" disabled={workspace === null || syncBlocked !== null || syncing} onclick={sync}>{t("settings.paths_card.sync_now")}</Button>
        <Button size="sm" variant="ghost" disabled={workspace === null} aria-label={t("settings.paths_card.open_the_workspace_mods_folder")} onclick={() => app.reveal("workspace").catch(() => {})}>{t("common.open")}</Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={workspace === null || dumping || !app.startupDone}
          title={t("settings.paths_card.writes_every_file_of_the")}
          onclick={dump}
        >
          {t("settings.paths_card.write_the_game_s_files")}
        </Button>
      {/snippet}
    </PathField>
  </div>
  <p class="qm-muted note">
    {#if workspace === null}
      {t("settings.paths_card.workspace_unset")}
    {:else if workspaceMode}
      {t("settings.paths_card.workspace_in_use")}
    {:else}
      {t("settings.paths_card.workspace_set")}
    {/if}
  </p>
</Panel>

<style>
  /* A hairline between path rows, like the other settings rows. */
  .paths :global(.field + .field) {
    margin-top: var(--qm-space-3);
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }
</style>
