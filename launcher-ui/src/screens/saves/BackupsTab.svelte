<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { Button, ConfirmDialog, EmptyState } from "../../components/ui";
  import type { SaveBackupEntry, SaveProfile } from "../../lib/bindings";
  import { formatBytes, formatTimestamp } from "../../lib/saves/format";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import NameDialog from "../profiles/NameDialog.svelte";

  interface Props {
    profile: SaveProfile;
    /** Why a backup cannot be made now, or null. */
    backupBlocked: string | null;
    /** Why a backup cannot be restored now, or null. */
    restoreBlocked: string | null;
    /** Why a backup cannot be deleted now, or null. */
    deleteBlocked: string | null;
  }

  let { profile, backupBlocked, restoreBlocked, deleteBlocked }: Props = $props();

  let backupOpen = $state(false);
  let restoreOpen = $state(false);
  let deleteOpen = $state(false);
  let target = $state<SaveBackupEntry | null>(null);

  // Never render `path`: backups are referred to by label, time and size only.
  const backups = $derived([...(profile.backups ?? [])].sort((a, b) => b.timestamp.localeCompare(a.timestamp)));

  async function backUp(label: string) {
    await saves.backup(profile.id, label);
    toasts.info(t("saves.common.backed_up", { name: profile.name }));
  }

  async function restore() {
    if (!target) return;
    await saves.restore(profile.id, target.id);
    toasts.info(t("saves.backups_tab.restored", { name: target.label }));
  }

  async function remove() {
    if (!target) return;
    await saves.deleteBackup(profile.id, target.id);
    toasts.info(t("saves.backups_tab.deleted", { name: target.label }));
  }

  function ask(entry: SaveBackupEntry, which: "restore" | "delete") {
    target = entry;
    if (which === "restore") restoreOpen = true;
    else deleteOpen = true;
  }
</script>

<div class="backups">
  {#if backups.length === 0}
    <EmptyState title={t("saves.backups_tab.no_backups_yet")} body={t("saves.backups_tab.empty_text")}>
      {#snippet action()}
        <Button variant="primary" disabled={backupBlocked !== null} onclick={() => (backupOpen = true)}>{t("saves.backups_tab.back_up_now")}</Button>
      {/snippet}
    </EmptyState>
  {:else}
    <div class="bar">
      <Button variant="primary" disabled={backupBlocked !== null} onclick={() => (backupOpen = true)}>{t("saves.backups_tab.back_up_now")}</Button>
      {#if backupBlocked}<span class="qm-muted reason">{backupBlocked}</span>{/if}
    </div>
    <ul class="list" aria-label={t("saves.backups_tab.backups")}>
      {#each backups as b (b.id)}
        <li class="row">
          <div class="info">
            <span class="label">{qm(b.label)}</span>
            <span class="qm-muted meta">{formatTimestamp(b.timestamp)}, {formatBytes(b.size_bytes)}</span>
          </div>
          <Button size="sm" disabled={restoreBlocked !== null} onclick={() => ask(b, "restore")}>
            {t("saves.backups_tab.restore")}
          </Button>
          <Button size="sm" variant="ghost" disabled={deleteBlocked !== null} onclick={() => ask(b, "delete")}>{t("common.delete")}</Button>
        </li>
      {/each}
    </ul>
    {#if restoreBlocked}<p class="qm-muted reason">{restoreBlocked}</p>{/if}
  {/if}
</div>

<NameDialog
  bind:open={backupOpen}
  title={t("saves.backups_tab.back_up_title", { name: profile.name })}
  label={t("saves.backups_tab.label")}
  submitLabel={t("saves.backups_tab.back_up")}
  initial={t("saves.common.manual_backup")}
  disabled={backupBlocked !== null}
  onsubmit={backUp}
/>
<ConfirmDialog
  bind:open={restoreOpen}
  title={t("saves.backups_tab.restore_this_backup")}
  body={target ? t("saves.backups_tab.restore_body", { slot: profile.name, name: target.label }) : ""}
  confirmLabel={t("saves.backups_tab.restore")}
  onconfirm={restore}
/>
<ConfirmDialog
  bind:open={deleteOpen}
  title={t("saves.backups_tab.delete_this_backup")}
  body={target ? t("saves.backups_tab.delete_body", { name: target.label }) : ""}
  confirmLabel={t("common.delete")}
  onconfirm={remove}
/>

<style>
  .backups {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .bar {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .reason {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .list {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) 0;
    border-bottom: 1px solid var(--qm-border);
  }

  .info {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .label {
    font-size: var(--qm-text-14);
    overflow-wrap: anywhere;
  }

  .meta {
    font-size: var(--qm-text-12);
  }
</style>
