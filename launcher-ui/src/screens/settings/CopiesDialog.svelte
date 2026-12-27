<script lang="ts">
  import { i18n, t } from "../../lib/i18n.svelte";
  import { Button, ConfirmDialog, Dialog } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands, type LeftoverBackup } from "../../lib/bindings";
  import { formatBytes } from "../../lib/saves/format";
  import { app } from "../../lib/stores/app.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    open?: boolean;
    copies: LeftoverBackup[];
    /** Called after a copy was deleted, to read the list again. */
    onchanged: () => Promise<void>;
  }

  let { open = $bindable(false), copies, onchanged }: Props = $props();

  let target = $state<LeftoverBackup | null>(null);
  let confirmOpen = $state(false);

  const total = $derived(copies.reduce((n, c) => n + c.size_bytes, 0));

  /** `unlinked-mods-20261102-181455` -> a local date and time. */
  function when(c: LeftoverBackup): string {
    const m = /(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})$/.exec(c.name);
    const d = m ? new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]) : c.modified ? new Date(c.modified * 1000) : null;
    if (!d || Number.isNaN(d.getTime())) return c.name;
    return d.toLocaleString(i18n.formatLocale(undefined), { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  }

  function ask(c: LeftoverBackup) {
    target = c;
    confirmOpen = true;
  }

  async function remove() {
    if (!target) return;
    const gone = target;
    await call(commands.leftoverBackupDelete(gone.name));
    toasts.info(t("settings.copies_dialog.deleted", { when: when(gone), size: formatBytes(gone.size_bytes) }));
    await onchanged();
  }
</script>

<Dialog
  bind:open
  title={t("settings.copies_dialog.copies_of_old_mods_folders")}
  description={t("settings.copies_dialog.when_the_game_folder_held")}
  size="lg"
>
  {#if copies.length === 0}
    <p class="note" data-testid="no-leftovers">{t("settings.copies_dialog.there_are_no_copies")}</p>
  {:else}
    <p class="note" data-testid="leftover-total">
      {t("settings.copies_dialog.total", { count: copies.length, size: formatBytes(total) })}
    </p>
    <ul class="copies" aria-label={t("settings.copies_dialog.copies_of_old_mods_folders")}>
      {#each copies as c (c.name)}
        <li data-testid="leftover-backup">
          <div class="what">
            <span class="when">{when(c)}</span>
            <span class="qm-muted meta">{t("settings.copies_dialog.size_files", { size: formatBytes(c.size_bytes), count: c.file_count })}</span>
            {#if c.contents.length > 0}
              <span class="qm-muted meta in" title={t("settings.copies_dialog.holds", { items: c.contents.join(", ") })}>{t("settings.copies_dialog.holds", { items: c.contents.join(", ") })}</span>
            {/if}
          </div>
          <Button size="sm" variant="danger" aria-label={t("settings.copies_dialog.delete_copy", { when: when(c) })} onclick={() => ask(c)}>{t("common.delete")}</Button>
        </li>
      {/each}
    </ul>
  {/if}
  {#snippet footer()}
    <Button onclick={() => app.reveal("backups").catch(() => {})}>{t("common.open_backups")}</Button>
    <Button variant="primary" onclick={() => (open = false)}>{t("common.done")}</Button>
  {/snippet}
</Dialog>

<ConfirmDialog
  bind:open={confirmOpen}
  title={t("settings.copies_dialog.delete_this_copy")}
  body={target ? t("settings.copies_dialog.delete_body", { when: when(target), size: formatBytes(target.size_bytes) }) : ""}
  confirmLabel={t("common.delete")}
  onconfirm={remove}
/>

<style>
  .note {
    margin: 0 0 var(--qm-space-2);
    font-size: var(--qm-text-13);
  }

  .copies {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .copies li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
    padding: var(--qm-space-2) 0;
    border-top: 1px solid var(--qm-border);
  }

  .what {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .when {
    font-size: var(--qm-text-13);
  }

  .meta {
    font-size: var(--qm-text-12);
  }

  .in {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

</style>
