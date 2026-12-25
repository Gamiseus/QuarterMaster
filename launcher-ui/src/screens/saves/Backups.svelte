<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { Button, ConfirmDialog, Section } from "../../components/ui";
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

<Section title={t("saves.slot_detail.backups")} flush>
  {#snippet actions()}
    <Button size="sm" disabled={backupBlocked !== null} title={backupBlocked ?? undefined} onclick={() => (backupOpen = true)}>{t("saves.backups_tab.back_up_now")}</Button>
  {/snippet}
  {#if backupBlocked}<p class="qm-muted small">{backupBlocked}</p>{/if}
  {#if backups.length === 0}
    <p class="qm-muted">{t("saves.backups_tab.empty_text")}</p>
  {:else}
    <ul aria-label={t("saves.backups_tab.backups")}>
      {#each backups as b (b.id)}
        <li>
          <span class="label">{qm(b.label)}</span>
          <span class="qm-muted meta">{formatTimestamp(b.timestamp)}</span>
          <span class="qm-muted size">{formatBytes(b.size_bytes)}</span>
          <span class="do">
            <Button size="sm" disabled={restoreBlocked !== null} onclick={() => ask(b, "restore")}>{t("saves.backups_tab.restore")}</Button>
            <Button size="sm" variant="ghost" disabled={deleteBlocked !== null} onclick={() => ask(b, "delete")}>{t("common.delete")}</Button>
          </span>
        </li>
      {/each}
    </ul>
    {#if restoreBlocked}<p class="qm-muted small">{restoreBlocked}</p>{/if}
  {/if}
</Section>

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
  p {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  ul + p {
    border-top: 1px solid var(--qm-border);
  }

  .small,
  .meta,
  .size {
    font-size: var(--qm-text-12);
    font-variant-numeric: tabular-nums;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--qm-space-3);
    min-height: calc(var(--qm-row-h) + 6px);
    padding: 3px var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  li + li {
    border-top: 1px solid var(--qm-border);
  }

  .label {
    flex: 1 1 10em;
    overflow-wrap: anywhere;
  }

  .size {
    min-width: 5em;
    text-align: right;
  }

  .do {
    display: flex;
    gap: var(--qm-space-1);
  }
</style>
