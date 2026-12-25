<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { IconChevronDown } from "../../../components/icons";
  import { Badge, Button, Callout, EmptyState, Screen, ScrollRegion, Skeleton } from "../../../components/ui";
  import type { CatalogEntry } from "../../../lib/bindings";
  import { formatUpdated } from "../../../lib/catalog/format";
  import { openExternal } from "../../../lib/external";
  import { formatTimestamp } from "../../../lib/saves/format";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import { installs } from "../../../lib/stores/installs.svelte";
  import { panelFocus } from "../../../lib/panel-focus";
  import { updates } from "../../../lib/stores/updates.svelte";
  import CatalogFilters from "./CatalogFilters.svelte";
  import CatalogInstall from "./CatalogInstall.svelte";
  import CatalogPage from "./CatalogPage.svelte";

  const LISTING_URL = "https://gamiseus.github.io/wiki/packaging-and-publishing/#listing-a-mod-in-the-launchers-browse-tab";

  // The catalog is fetched the first time Browse opens, not at startup.
  $effect(() => untrack(() => catalog.ensureLoaded()));

  // The update check also asks GitHub for releases the list does not name yet, and refreshes
  // Browse when it finds one.
  const refresh = () => {
    catalog.refresh().catch(() => {});
    updates.refresh().catch(() => {});
  };

  type By = "name" | "stars" | "updated";
  /** A clicked column head; none keeps the list's own order. */
  let sort = $state<By | null>(null);
  const list = $derived(catalog.result.status === "ready" ? catalog.result.data.catalog.filter((e) => !catalog.installedOnly || e.installed) : []);
  const time = (e: CatalogEntry) => new Date(e.updated_at).getTime() || 0;
  const SORTS: Record<By, (a: CatalogEntry, b: CatalogEntry) => number> = {
    name: (a, b) => a.name.localeCompare(b.name),
    stars: (a, b) => b.stargazers_count - a.stargazers_count,
    updated: (a, b) => time(b) - time(a),
  };
  const rows = $derived(sort ? [...list].sort(SORTS[sort]) : list);
  /** The mod list has no star counts today: a column of nothing stays away. */
  const stars = $derived(list.some((e) => e.stargazers_count > 0));

  /** Why every Install button is off right now; said once, at the foot. */
  const held = $derived(installs.blockReason());

  /** Why the game would skip the newest version, if it would. */
  const skipped = (e: CatalogEntry) => (e.versions ?? []).find((v) => v.download_url === e.download_url)?.skipped ?? null;

  let width = $state(0);
  let fontSize = $state(14);
  let area = $state<HTMLElement | null>(null);
  const beside = $derived(width >= fontSize * 58);
  let pickedId = $state<string | null>(null);
  /** The page lies over the list where there is no room beside it. */
  let overOpen = $state(false);
  const picked = $derived(rows.find((e) => e.id === pickedId) ?? (beside ? (rows[0] ?? null) : null));

  $effect(() => {
    void width;
    if (area) fontSize = parseFloat(getComputedStyle(area).fontSize) || 14;
  });

  function open(e: CatalogEntry) {
    pickedId = e.id;
    overOpen = true;
  }

  function onrowkey(ev: KeyboardEvent, i: number) {
    const to = ev.key === "ArrowDown" ? i + 1 : ev.key === "ArrowUp" ? i - 1 : ev.key === "Home" ? 0 : ev.key === "End" ? rows.length - 1 : -1;
    if (!rows[to]) return;
    ev.preventDefault();
    pickedId = rows[to].id;
    area?.querySelectorAll<HTMLElement>(".row .name")[to]?.focus();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !beside && overOpen && !e.defaultPrevented && (overOpen = false)} />

{#snippet head(by: By, label: string)}
  <span role="columnheader" class={by} aria-sort={sort === by ? (by === "name" ? "ascending" : "descending") : "none"}>
    <button type="button" onclick={() => (sort = sort === by ? null : by)}>{label}{#if sort === by}<IconChevronDown />{/if}</button>
  </span>
{/snippet}

<div class="browse" bind:this={area} bind:clientWidth={width}>
  <Screen title={t("common.browse")} intro={t("mods.browse_tab.mods_published_for_mud_and")} scroll={false}>
    {#snippet actions()}
      <Button onclick={refresh}>{t("common.refresh")}</Button>
    {/snippet}
    <div class="top">
      <CatalogFilters />
      {#if catalog.result.status === "ready"}
        {@const r = catalog.result.data}
        <!-- The site with the mod list could not be reached: the last good copy is shown. -->
        {#if r.offline && r.copy_from}
          <Callout tone="info" title={t("mods.browse_tab.offline_copy", { when: formatTimestamp(r.copy_from) })}>
            <p>{t("mods.browse_tab.the_mod_list_site_could")}</p>
          </Callout>
        {:else if r.error_message}
          <Callout tone="warn" title={t("mods.browse_tab.could_not_load_the_mod")}>
            <p>{qm(r.error_message)}</p>
          </Callout>
        {/if}
      {/if}
    </div>
    <ScrollRegion class="table-scroll edge" label={t("common.browse")}>
      {#if catalog.result.status === "loading"}
        <div class="loading" aria-busy="true" aria-label={t("mods.browse_tab.loading_the_catalog")}><Skeleton lines={8} /></div>
      {:else if rows.length > 0}
        <div role="table" aria-label={t("common.browse")} class={{ stars }}>
          <div class="thead" role="row">
            {@render head("name", t("components.search_box.mod"))}
            <span role="columnheader" class="version">{t("common.version")}</span>
            {#if stars}{@render head("stars", t("mods.catalog_card.stars"))}{/if}
            {@render head("updated", t("mods.catalog_card.updated"))}
            <span role="columnheader" class="get"></span>
          </div>
          {#each rows as e, i (e.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
            <div role="row" class={["row", { selected: picked?.id === e.id }]} onclick={(ev) => !(ev.target as HTMLElement).closest(".get") && open(e)}>
              <span role="cell" class="line">
                <button type="button" class="name" aria-pressed={picked?.id === e.id} onkeydown={(ev) => onrowkey(ev, i)}>{e.name}</button>
                <span class="qm-muted">{e.owner}</span>
                {#if e.installed}<Badge tone="ok">{t("mods.catalog_card.installed", { version: e.installed_version ?? "" })}</Badge>{/if}
              </span>
              <span role="cell" class="version">{e.latest_version ?? ""}</span>
              {#if stars}<span role="cell" class="stars">{e.stargazers_count || ""}</span>{/if}
              <span role="cell" class="updated">{e.updated_at ? formatUpdated(e.updated_at) : ""}</span>
              <span role="cell" class="get"><CatalogInstall entry={e} /></span>
              {#if e.description || skipped(e)}
                <span role="cell" class="what">
                  {#if e.description}<span class="say" title={e.description}>{e.description}</span>{/if}
                  {#if skipped(e)}<span class="skip">{t("mods.catalog_card.skipped", { name: e.name, reason: qm(skipped(e) ?? "") })}</span>{/if}
                </span>
              {/if}
            </div>
          {/each}
        </div>
      {:else if catalog.filtering || !catalog.result.data.error_message}
        <EmptyState title={t("mods.browse_tab.no_mods_match")} body={t("mods.browse_tab.no_match_text")}>
          {#snippet action()}
            <Button onclick={() => catalog.clearFilters()}>{t("mods.browse_tab.clear_filters")}</Button>
          {/snippet}
        </EmptyState>
      {/if}
    </ScrollRegion>
    <p class="foot">
      {#if held}<span class="held" role="status">{held}</span>{/if}
      {t("mods.browse_tab.made_a_mod")}
      <button type="button" class="qm-link" onclick={() => openExternal(LISTING_URL)}>{t("mods.browse_tab.how_to_list")}</button>
    </p>
  </Screen>
  {#if beside && picked}
    <aside aria-label={picked.name}><CatalogPage entry={picked} /></aside>
  {:else if overOpen && picked}
    <div class="over" role="dialog" {@attach panelFocus} aria-modal="false" aria-label={picked.name}><CatalogPage entry={picked} onclose={() => (overOpen = false)} /></div>
  {/if}
</div>

<style>
  .browse {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  aside {
    display: flex;
    flex: 0 0 clamp(22em, 36%, 60em);
    min-width: 0;
    border-left: 1px solid var(--qm-border);
  }

  .over {
    position: absolute;
    inset: 0 0 0 auto;
    z-index: var(--qm-z-panel);
    display: flex;
    width: min(40em, 94%);
    border-left: 1px solid var(--qm-border);
  }

  .top {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
  }

  .top p {
    margin: 0;
  }

  .browse :global(.table-scroll) {
    flex: 1;
    min-height: 0;
    container-type: inline-size;
  }

  .loading {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  /* The columns after the name are as wide as what is in them, the same in every row. */
  [role="table"] {
    display: grid;
    grid-template-columns: minmax(0, 1fr) repeat(3, auto);
    font-size: var(--qm-text-13);
  }

  .stars[role="table"] {
    grid-template-columns: minmax(0, 1fr) repeat(4, auto);
  }

  .thead,
  .row {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    column-gap: var(--qm-space-4);
    padding: 0 var(--qm-space-3) 0 var(--qm-space-4);
  }

  .thead {
    position: sticky;
    top: 0;
    z-index: 1;
    align-items: center;
    min-height: var(--qm-row-h);
    border-bottom: 1px solid var(--qm-border);
    background: linear-gradient(var(--qm-band), var(--qm-band)) var(--qm-canvas);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    white-space: nowrap;
  }

  .thead button {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font-size: inherit;
  }

  .thead button:hover {
    color: var(--qm-text);
  }

  .thead > .name {
    color: inherit;
    font-size: inherit;
    font-weight: inherit;
  }

  .row {
    align-items: baseline;
    padding-block: 6px;
    border-bottom: 1px solid var(--qm-border);
  }

  .row:hover {
    background: var(--qm-hover);
  }

  .row.selected {
    background: var(--qm-raised);
  }

  .row.selected > .get :global(button) {
    background: var(--qm-canvas);
  }

  /* Under the name, across the whole row. */
  .what {
    display: flex;
    grid-column: 1 / -1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    max-width: 110ch;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .line > .qm-muted {
    font-size: var(--qm-text-12);
  }

  .name {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    font-weight: 600;
    text-align: left;
  }

  .thead .name {
    font-weight: 400;
  }

  .say {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .skip {
    color: var(--qm-warn);
    font-size: var(--qm-text-12);
  }

  .version,
  .stars > * > .stars,
  .updated {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .get {
    display: flex;
    justify-content: flex-end;
    text-align: right;
  }

  /* No room for every column: the name, the version and the button stay. */
  @container (max-width: 34em) {
    [role="table"],
    .stars[role="table"] {
      grid-template-columns: minmax(0, 1fr) repeat(2, auto);
    }

    .row > :is(.updated, .stars) {
      display: none;
    }

    /* Their heads stay, to sort by. */
    .thead {
      display: flex;
      flex-wrap: wrap;
      gap: 0 var(--qm-space-4);
    }

    .thead > .version {
      display: none;
    }
  }

  .foot {
    flex: none;
    margin: 0;
    padding: 6px var(--qm-space-4);
    box-shadow: inset 0 1px var(--qm-border);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .held {
    margin-right: var(--qm-space-3);
    color: var(--qm-warn);
  }
</style>
