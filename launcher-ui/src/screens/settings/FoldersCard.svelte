<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Section } from "../../components/ui";
  import type { RevealKind } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";

  // Fixed kinds only: the backend resolves each to its folder, so no path ever comes from the UI.
  const FOLDERS: { kind: RevealKind; label: string; open: string }[] = $derived([
    { kind: "data_dir", label: t("settings.folders_card.data"), open: t("settings.folders_card.open_data") },
    { kind: "library", label: t("settings.folders_card.library"), open: t("settings.folders_card.open_library") },
    { kind: "profile_dir", label: t("settings.folders_card.profile"), open: t("settings.folders_card.open_profile") },
    { kind: "logs", label: t("settings.folders_card.logs"), open: t("settings.folders_card.open_logs") },
    { kind: "game_dir", label: t("settings.folders_card.game"), open: t("settings.folders_card.open_game") },
    { kind: "save_dir", label: t("settings.folders_card.saves"), open: t("settings.folders_card.open_saves") },
  ]);

  /** Where everything is kept, shown under the data folder's name. */
  const dataDir = $derived(app.info?.data_dir ?? undefined);
</script>

<Section title={t("settings.folders_card.folders")} level={2} flush class="settings-card" data-part="folders" tabindex={-1}>
  <ul class="list" aria-label={t("settings.folders_card.folders")}>
    {#each FOLDERS as f (f.kind)}
      <li data-setting={f.label}>
        <span class="name">
          {f.label}
          {#if f.kind === "data_dir" && dataDir}<span class="qm-muted path">{dataDir}</span>{/if}
        </span>
        <Button size="sm" aria-label={f.open} onclick={() => app.reveal(f.kind).catch(() => {})}>
          {t("common.open")}
        </Button>
      </li>
    {/each}
  </ul>
</Section>

<style>
  .list {
    /* Two folders beside each other where both fit; the first one's path takes the line. */
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15em), 1fr));
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-3);
    min-height: calc(var(--qm-row-h) + 8px);
    padding: 3px var(--qm-space-3);
    /* Drawn over the box's own edge in the last line. */
    margin-bottom: -1px;
    border-bottom: 1px solid var(--qm-border);
  }

  li:first-child {
    grid-column: 1 / -1;
  }

  .name {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .path {
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }
</style>
