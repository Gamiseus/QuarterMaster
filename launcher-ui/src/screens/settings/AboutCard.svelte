<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, KeyValueList, Section } from "../../components/ui";
  import { openExternal } from "../../lib/external";
  import { setup } from "../../lib/stores/setup.svelte";
  import { app } from "../../lib/stores/app.svelte";

  const info = $derived(app.info);
  const gameVersion = $derived(info?.game.status === "ready" && info.game.data ? info.game.data.version : t("settings.about_card.not_detected"));
  const rows = $derived(
    info
      ? [
          { label: t("common.version"), value: info.version },
          { label: t("settings.about_card.data"), value: info.is_portable ? t("settings.about_card.data_portable") : t("settings.about_card.data_appdata") },
          { label: t("settings.about_card.game_version"), value: gameVersion },
        ]
      : [],
  );
</script>

<Section title={t("settings.about_card.about")} level={2} class="settings-card" data-part="about" tabindex={-1}>
  <KeyValueList label={t("settings.about_card.about_quartermaster")} items={rows} />
  <div class="links">
    <Button size="sm" onclick={() => (setup.reportOpen = true)}>{t("settings.about_card.report")}</Button>
    <Button size="sm" variant="ghost" onclick={() => void openExternal("https://gamiseus.github.io/")}>{t("settings.about_card.website")}</Button>
    <Button size="sm" variant="ghost" onclick={() => void openExternal("https://github.com/Gamiseus/QuarterMaster")}>{t("settings.about_card.github")}</Button>
  </div>
</Section>

<style>
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
  }
</style>
