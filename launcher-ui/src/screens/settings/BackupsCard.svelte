<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, FieldRow, Section, Switch, TextField } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands, type LeftoverBackup } from "../../lib/bindings";
  import { formatBytes } from "../../lib/saves/format";
  import { clampBackups } from "../../lib/settings/form";
  import { app } from "../../lib/stores/app.svelte";
  import CopiesDialog from "./CopiesDialog.svelte";

  const s = $derived(app.settings);
  const disabled = $derived(!app.startupDone || !s);

  /** The number as typed; saved (clamped to 1..100) when the field loses focus. */
  let keep = $state("");

  $effect(() => {
    const saved = s?.max_save_backups;
    untrack(() => (keep = saved === undefined ? "" : String(saved)));
  });

  /** Copies the launcher made of real `Mods` folders it found in the game folder; their row shows only while there are some. */
  let copies = $state<LeftoverBackup[]>([]);
  let copiesOpen = $state(false);

  async function loadCopies() {
    try {
      copies = await call(commands.leftoverBackupsList());
    } catch {
      // call() showed the error.
    }
  }

  $effect(() => {
    if (app.startupDone) void loadCopies();
  });

  const total = $derived(copies.reduce((n, c) => n + c.size_bytes, 0));

  function commit() {
    if (!s) return;
    // Emptied is not a number: a 1 here would delete every backup but one.
    if (!keep.trim()) {
      keep = String(s.max_save_backups);
      return;
    }
    const n = clampBackups(Number(keep));
    keep = String(n);
    if (n !== s.max_save_backups) app.updateSettings({ max_save_backups: n }).catch(() => {});
  }
</script>

<Section title={t("settings.backups_card.backups")} level={2} class="settings-card" data-part="backups" tabindex={-1}>
  <div>
    <FieldRow label={t("settings.backups_card.back_up_saves_automatically")} help={t("settings.backups_card.auto_help")}>
      <Switch
        label={t("settings.backups_card.back_up_saves_automatically")}
        hideLabel
        {disabled}
        bind:checked={() => s?.auto_backup_saves ?? false, (v) => app.updateSettings({ auto_backup_saves: v }).catch(() => {})}
      />
    </FieldRow>
    <FieldRow
      label={t("settings.backups_card.keep_auto_backups")}
      help={t("settings.backups_card.keep_help")}
    >
      <TextField
        class="number"
        label={t("settings.backups_card.keep_auto_backups")}
        hideLabel
        type="number"
        min="1"
        max="100"
        {disabled}
        bind:value={keep}
        onblur={commit}
      />
    </FieldRow>
    <FieldRow label={t("settings.backups_card.backups_folder")} help={t("settings.backups_card.folder_help")}>
      <Button size="sm" aria-label={t("settings.backups_card.open_the_backups_folder")} onclick={() => app.reveal("backups").catch(() => {})}>{t("common.open")}</Button>
    </FieldRow>
    {#if copies.length > 0}
      <div data-testid="leftover-row">
        <FieldRow
          label={t("settings.backups_card.copies_of_old_mods_folders")}
          help={t("settings.backups_card.copies_help", { count: copies.length, size: formatBytes(total) })}
        >
          <Button size="sm" aria-label={t("settings.backups_card.review_the_copies_of_old")} onclick={() => (copiesOpen = true)}>{t("common.review_more")}</Button>
        </FieldRow>
      </div>
    {/if}
  </div>
</Section>
<CopiesDialog bind:open={copiesOpen} {copies} onchanged={loadCopies} />
