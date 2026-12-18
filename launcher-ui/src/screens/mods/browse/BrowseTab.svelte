<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Callout, EmptyState, Skeleton } from "../../../components/ui";
  import { openExternal } from "../../../lib/external";
  import { formatTimestamp } from "../../../lib/saves/format";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import CatalogCard from "./CatalogCard.svelte";
  import CatalogFilters from "./CatalogFilters.svelte";

  const LISTING_URL = "https://gamiseus.github.io/wiki/packaging-and-publishing/#listing-a-mod-in-the-launchers-browse-tab";

  // The catalog is fetched the first time Browse opens, not at startup.
  $effect(() => untrack(() => catalog.ensureLoaded()));
</script>

<div class="browse">
  <p class="qm-muted intro">{t("mods.browse_tab.mods_published_for_mud_and")}</p>
  <p class="qm-muted intro">
    {t("mods.browse_tab.made_a_mod")}
    <button type="button" class="link" onclick={() => openExternal(LISTING_URL)}>{t("mods.browse_tab.how_to_list")}</button>
  </p>
  <CatalogFilters />
  {#if catalog.result.status === "loading"}
    <div class="grid" aria-busy="true" aria-label={t("mods.browse_tab.loading_the_catalog")}>
      {#each [1, 2, 3, 4] as n (n)}
        <div class="placeholder"><Skeleton lines={4} /></div>
      {/each}
    </div>
  {:else}
    {@const r = catalog.result.data}
    <!-- The site with the mod list could not be reached: the last good copy is shown. -->
    {#if r.offline && r.copy_from}
      <Callout tone="info" title={t("mods.browse_tab.offline_copy", { when: formatTimestamp(r.copy_from) })}>
        <p>{t("mods.browse_tab.the_mod_list_site_could")}</p>
        {#snippet action()}
          <Button size="sm" onclick={() => catalog.refresh().catch(() => {})}>{t("common.refresh")}</Button>
        {/snippet}
      </Callout>
    {:else if r.error_message}
      <Callout tone="warn" title={t("mods.browse_tab.could_not_load_the_mod")}>
        <p>{qm(r.error_message)}</p>
        {#snippet action()}
          <Button size="sm" onclick={() => catalog.refresh().catch(() => {})}>{t("common.refresh")}</Button>
        {/snippet}
      </Callout>
    {/if}
    {#if r.catalog.length > 0}
      <div class="grid">
        {#each r.catalog as entry (entry.id)}
          <CatalogCard {entry} />
        {/each}
      </div>
    {:else if catalog.filtering || !r.error_message}
      <EmptyState title={t("mods.browse_tab.no_mods_match")} body={t("mods.browse_tab.no_match_text")}>
        {#snippet action()}
          <Button onclick={() => catalog.clearFilters()}>{t("mods.browse_tab.clear_filters")}</Button>
        {/snippet}
      </EmptyState>
    {/if}
  {/if}
</div>

<style>
  .browse {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .intro {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--qm-detail-w) * 0.8), 1fr));
    gap: var(--qm-space-3);
  }

  .placeholder {
    padding: var(--qm-space-4);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
  }
</style>
