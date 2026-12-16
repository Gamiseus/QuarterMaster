<script lang="ts">
  import RichText from "../../components/ui/RichText.svelte";
  import { qm, t } from "../../lib/i18n.svelte";
  import { Badge, Button, Callout, Dialog } from "../../components/ui";
  import type { ManualImportResult } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { setup } from "../../lib/stores/setup.svelte";

  let busy = $state(false);
  let result = $state<ManualImportResult | null>(null);

  const found = $derived(setup.manual);
  const open = $derived((found !== null && !setup.manualDismissed) || result !== null);
  const fresh = $derived(found?.mods.filter((m) => m.installed_version === null) ?? []);
  const gameBusy = $derived(game.status.stage.stage !== "idle" && game.status.stage.stage !== "failed");

  async function run() {
    busy = true;
    try {
      result = await setup.importManual();
    } catch {
      // call() reported it; the dialog stays open.
    } finally {
      busy = false;
    }
  }

  function close() {
    if (busy) return;
    result = null;
    setup.closeManual();
  }
</script>

<Dialog
  bind:open={() => open, (v) => !v && close()}
  title={result ? t("setup.manual_install_dialog.title_done") : t("setup.manual_install_dialog.title")}
  description={result ? undefined : t("setup.manual_install_dialog.intro")}
  size="lg"
  dismissible={!busy}
  explicitClose
>
  {#if result}
    <div class="body" data-testid="manual-result">
      <p class="line">
        {#if result.imported.length > 0}
          {t(result.enabled ? "setup.manual_install_dialog.imported_on" : "setup.manual_install_dialog.imported_vanilla", { count: result.imported.length, mods: result.imported.join(", ") })}
        {:else}
          {t("setup.manual_install_dialog.none_imported")}
        {/if}
      </p>
      {#if result.unversioned.length > 0}
        <Callout tone="info" title={t("setup.manual_install_dialog.no_version_stated")}>
          {t("setup.manual_install_dialog.unversioned", { count: result.unversioned.length, mods: result.unversioned.join(", ") })}
        </Callout>
      {/if}
      {#if result.skipped.length > 0}
        <Callout tone="warn" title={t("setup.manual_install_dialog.left_out")}>
          <ul class="plain">
            {#each result.skipped as s (s.folder)}
              <li><code>{s.folder}</code>: {qm(s.reason)}</li>
            {/each}
          </ul>
        </Callout>
      {/if}
      <p class="qm-muted line">
        {#if result.backup_dir}{t("setup.manual_install_dialog.moved")}{/if}
        {#if result.loader_removed}{t("setup.manual_install_dialog.loader_removed")}{/if}
      </p>
    </div>
  {:else if found}
    <div class="body">
      {#if found.mods.length > 0}
        <ul class="mods" aria-label={t("setup.manual_install_dialog.mods_found_in_the_game")}>
          {#each found.mods as m (m.folder)}
            <li>
              <span class="name">{m.name}</span>
              <span class="qm-muted version">{m.version_missing ? t("setup.manual_install_dialog.no_version") : m.version}</span>
              {#if m.installed_version !== null}
                <Badge tone="neutral">{t("setup.manual_install_dialog.already_installed", { version: m.installed_version })}</Badge>
              {:else if m.version_missing}
                <Badge tone="info">{t("setup.manual_install_dialog.imported_as_0_0_0")}</Badge>
              {/if}
            </li>
          {/each}
        </ul>
      {:else if found.has_mods_folder}
        <p class="qm-muted line">{t("setup.manual_install_dialog.the_mods_folder_holds_no")}</p>
      {/if}
      {#if found.unreadable.length > 0}
        <Callout tone="warn" title={t("setup.manual_install_dialog.cannot_be_read")}>
          <ul class="plain">
            {#each found.unreadable as u (u.folder)}
              <li><code>{u.folder}</code>: {qm(u.reason)}</li>
            {/each}
          </ul>
        </Callout>
      {/if}
      <Callout tone="info" title={t("setup.manual_install_dialog.what_import_does")}>
        <ul class="plain">
          {#if fresh.length > 0}
            <li>{t("setup.manual_install_dialog.does_copy", { count: fresh.length })}</li>
          {/if}
          {#if found.has_mods_folder}
            <li><RichText key="setup.manual_install_dialog.does_move" /></li>
          {/if}
          {#if found.has_loader}
            <li><RichText key="setup.manual_install_dialog.does_delete" /></li>
          {/if}
        </ul>
      </Callout>
      {#if gameBusy}
        <p class="qm-muted line">{t("setup.manual_install_dialog.close_the_game_to_import")}</p>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if result}
      {#if result.backup_dir}
        <Button onclick={() => app.reveal("backups").catch(() => {})}>{t("common.open_backups")}</Button>
      {/if}
      <Button variant="primary" onclick={close}>{t("common.done")}</Button>
    {:else}
      <Button disabled={busy} onclick={close}>{t("setup.manual_install_dialog.not_now")}</Button>
      <Button variant="primary" disabled={busy || gameBusy} onclick={run}>{busy ? t("setup.manual_install_dialog.importing") : t("setup.manual_install_dialog.import")}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .line {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .mods {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
  }

  .mods li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-3);
  }

  .mods li + li {
    border-top: 1px solid var(--qm-border);
  }

  .name {
    font-weight: 600;
  }

  .version {
    margin-right: auto;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding-left: var(--qm-space-4);
  }

  code {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }
</style>
