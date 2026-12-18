<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Select, TextField } from "../../../components/ui";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import { updates } from "../../../lib/stores/updates.svelte";

  // The update check also asks GitHub for releases the list does not name yet, and refreshes
  // Browse when it finds one.
  const refresh = () => {
    catalog.refresh().catch(() => {});
    updates.refresh().catch(() => {});
  };

  const SOURCES: { value: string | null; label: string }[] = $derived([
    { value: null, label: t("mods.catalog_filters.all_sources") },
    { value: "GitHub", label: "GitHub" },
    { value: "NexusMods", label: "Nexus Mods" },
  ]);

  const topicItems = $derived([
    { value: null as string | null, label: t("mods.catalog_filters.all_topics") },
    ...catalog.topics.map((topic) => ({ value: topic as string | null, label: topic })),
  ]);
</script>

<div class="filters">
  <TextField
    class="search"
    label={t("mods.catalog_filters.search")}
    placeholder={t("mods.catalog_filters.search_placeholder")}
    value={catalog.text}
    oninput={(e) => catalog.setText(e.currentTarget.value)}
  />
  <Select
    class="pick"
    label={t("mods.catalog_filters.topic")}
    items={topicItems}
    bind:value={() => catalog.query.topic, (v) => catalog.setTopic(v ?? null)}
  />
  <Select
    class="pick"
    label={t("mods.catalog_filters.source")}
    items={SOURCES}
    bind:value={() => catalog.query.source, (v) => catalog.setSource(v ?? null)}
  />
  <Button onclick={refresh}>{t("common.refresh")}</Button>
</div>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-3);
  }

  .filters :global(.search) {
    flex: 1;
    min-width: calc(var(--qm-detail-w) / 2);
  }

  .filters :global(.pick) {
    width: calc(var(--qm-detail-w) / 2);
  }
</style>
