<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Checkbox, Select, TextField } from "../../../components/ui";
  import { catalog } from "../../../lib/stores/catalog.svelte";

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
    hideLabel
    placeholder={t("mods.catalog_filters.search_placeholder")}
    value={catalog.text}
    oninput={(e) => catalog.setText(e.currentTarget.value)}
  />
  <Select
    class="pick"
    label={t("mods.catalog_filters.topic")}
    hideLabel
    items={topicItems}
    bind:value={() => catalog.query.topic, (v) => catalog.setTopic(v ?? null)}
  />
  <Select
    class="pick"
    label={t("mods.catalog_filters.source")}
    hideLabel
    items={SOURCES}
    bind:value={() => catalog.query.source, (v) => catalog.setSource(v ?? null)}
  />
  <Checkbox label={t("mods.mods_screen.installed")} bind:checked={catalog.installedOnly} />
</div>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .filters :global(.search) {
    flex: 3 1 14em;
    max-width: 40em;
  }

  .filters :global(.pick) {
    flex: 1 1 11em;
    max-width: 18em;
  }
</style>
