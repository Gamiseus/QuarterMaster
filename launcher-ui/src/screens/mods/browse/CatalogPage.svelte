<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { IconClose } from "../../../components/icons";
  import { Badge, Button, Heading, IconButton, KeyValueList, ScrollRegion, Section } from "../../../components/ui";
  import type { CatalogEntry, CatalogVersion } from "../../../lib/bindings";
  import { formatLicense, formatUpdated } from "../../../lib/catalog/format";
  import { openExternal } from "../../../lib/external";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import { installs } from "../../../lib/stores/installs.svelte";
  import CatalogInstall from "./CatalogInstall.svelte";

  interface Props {
    entry: CatalogEntry;
    /** Set where the page lies over the list. */
    onclose?: () => void;
  }

  let { entry, onclose }: Props = $props();
  /** Beside the list, its row has the button and these facts; over it, this page is the only place. */
  const alone = $derived(onclose !== undefined);

  const nexus = $derived(entry.source_type === "NexusMods");
  const blocked = $derived(installs.blockReason());
  const versions = $derived(entry.versions ?? []);
  // Why the game would skip the latest with this QuarterMaster (its min_qm or qm_features).
  const latestSkip = $derived(versions.find((v) => v.download_url === entry.download_url)?.skipped ?? null);
  // A reason that holds for every version (a mod the game no longer needs) is said once, above the list.
  const everySkip = $derived(latestSkip && versions.every((v) => v.skipped === latestSkip) ? latestSkip : null);
  // The reasons follow a mod's name and have no period: "needs QuarterMaster 3.1.0 or newer (this is 3.0.2)".
  const skipText = (name: string, why: string) => t("mods.catalog_card.skipped", { name, reason: qm(why) });
  const installVersion = (v: CatalogVersion) => catalog.installVersion(entry, v).catch(() => {});

  const facts = $derived(
    [
      // The mod list has no star counts (it is not read from GitHub's API); a 0 would only mislead.
      alone && !nexus && entry.stargazers_count > 0 && { label: t("mods.catalog_card.stars"), value: String(entry.stargazers_count) },
      alone && entry.latest_version && { label: t("common.version"), value: entry.latest_version },
      // A release found before the mod list names it can have no date.
      alone && entry.updated_at && { label: t("mods.catalog_card.updated"), value: formatUpdated(entry.updated_at) },
      !nexus && { label: t("mods.catalog_card.license"), value: formatLicense(entry.license) },
      entry.topics.length > 0 && { label: t("mods.catalog_card.topics"), value: entry.topics.join(", ") },
    ].filter((x) => !!x),
  );
</script>

<div class="page" data-testid="catalog-page">
  <header>
    <div class="name">
      <Heading level={1}>{entry.name}</Heading>
      {#if onclose}<IconButton icon={IconClose} label={t("common.close")} onclick={onclose} />{/if}
    </div>
    <p class="qm-muted small">
      {entry.owner}
      {#if alone && entry.installed}<Badge tone="ok">{t("mods.catalog_card.installed", { version: entry.installed_version ?? "" })}</Badge>{/if}
    </p>
    {#if alone || !nexus}
      <div class="actions">
        {#if alone}<CatalogInstall {entry} primary />{/if}
        {#if !nexus}<Button onclick={() => openExternal(entry.html_url)}>{t("mods.catalog_card.open_page")}</Button>{/if}
      </div>
    {/if}
  </header>
  <ScrollRegion class="page-body" label={entry.name}>
    {#if entry.description}<p class="say">{entry.description}</p>{/if}
    {#if alone && latestSkip}<p class="skip">{skipText(entry.name, latestSkip)}</p>{/if}
    {#if facts.length > 0}<Section title={t("common.details")}><KeyValueList label={entry.name} items={facts} /></Section>{/if}
    {#if versions.length > 1}
      <Section title={t("mods.catalog_card.versions")} flush>
        <p class="qm-muted about">{t("mods.catalog_card.versions_body")}</p>
        <ul aria-label={t("mods.catalog_card.versions_list", { name: entry.name })}>
          {#each versions as v (v.download_url)}
            <li>
              <span class="number">{v.version}</span>
              <span class="tags">
                {#if v.prerelease}<Badge tone="warn">{t("mods.catalog_card.versions_beta")}</Badge>{/if}
                {#if v.download_url === entry.download_url}<Badge>{t("mods.catalog_card.versions_latest")}</Badge>{/if}
                {#if entry.installed && v.version === entry.installed_version}<Badge tone="ok">{t("mods.catalog_card.versions_yours")}</Badge>{/if}
                {#if v.released_at}<span class="qm-muted">{formatUpdated(v.released_at)}</span>{/if}
              </span>
              <!-- The newest one is what the row's own button installs. -->
              {#if v.download_url !== entry.download_url}
                <Button size="sm" disabled={blocked !== null} title={blocked ?? undefined} onclick={() => installVersion(v)}>
                  {entry.installed && v.version === entry.installed_version ? t("plan.reinstall") : t("mods.catalog_card.install_version", { version: v.version })}
                </Button>
              {/if}
              {#if v.skipped && !everySkip}<p class="skip why">{skipText(`${entry.name} ${v.version}`, v.skipped)}</p>{/if}
            </li>
          {/each}
        </ul>
      </Section>
    {/if}
  </ScrollRegion>
</div>

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--qm-panel);
  }

  header {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 2px;
    padding: var(--qm-space-3) var(--qm-space-4);
    box-shadow: inset 0 -1px var(--qm-border);
  }

  .name {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--qm-space-2);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    margin-top: var(--qm-space-2);
  }

  .page :global(.page-body) {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-height: 0;
    padding: var(--qm-space-3) var(--qm-space-4) var(--qm-space-5);
  }


  p {
    margin: 0;
  }

  .small {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  .say {
    max-width: var(--qm-measure);
    font-size: var(--qm-text-13);
  }

  .skip {
    color: var(--qm-warn);
    font-size: var(--qm-text-12);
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
    border-top: 1px solid var(--qm-border);
    font-variant-numeric: tabular-nums;
  }

  .about {
    padding: var(--qm-space-2) var(--qm-space-3);
    font-size: var(--qm-text-12);
  }

  .number {
    min-width: 4.5em;
  }

  .tags {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
    font-size: var(--qm-text-12);
  }

  /* Under its version, over the whole row. */
  .why {
    flex-basis: 100%;
    padding-bottom: var(--qm-space-2);
  }
</style>
