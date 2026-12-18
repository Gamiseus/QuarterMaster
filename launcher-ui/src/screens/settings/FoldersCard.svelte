<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, FieldRow, Panel, StencilHeading } from "../../components/ui";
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

<Panel class="settings-card">
  <StencilHeading level={2}>{t("settings.folders_card.folders")}</StencilHeading>
  <ul class="list" aria-label={t("settings.folders_card.folders")}>
    {#each FOLDERS as f (f.kind)}
      <li>
        <FieldRow label={f.label} help={f.kind === "data_dir" ? dataDir : undefined}>
          <Button size="sm" aria-label={f.open} onclick={() => app.reveal(f.kind).catch(() => {})}>
            {t("common.open")}
          </Button>
        </FieldRow>
      </li>
    {/each}
  </ul>
</Panel>

<style>
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* The FieldRow divider sits between rows, not under the last one. */
  .list li:last-child :global(.qm-field-row) {
    border-bottom: 0;
  }

  /* The data folder's path wraps anywhere, like every path. */
  .list :global(.help) {
    overflow-wrap: anywhere;
  }
</style>
