<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Button, ConfirmDialog, Dialog } from "../../../components/ui";
  import type { CatalogEntry, CatalogVersion } from "../../../lib/bindings";
  import { formatLicense, formatUpdated } from "../../../lib/catalog/format";
  import { openExternal } from "../../../lib/external";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import { installs } from "../../../lib/stores/installs.svelte";

  interface Props {
    entry: CatalogEntry;
  }

  let { entry }: Props = $props();

  const uid = $props.id();
  const nexus = $derived(entry.source_type === "NexusMods");
  const reason = $derived(entry.download_url ? installs.blockReason() : t("mods.catalog_card.no_download"));
  // The list can name an older release than the one installed (the site has not caught up yet).
  let olderOpen = $state(false);
  const install = () => catalog.install(entry).catch(() => {});
  // The other releases the mod list names (older ones, betas): picked in a dialog.
  let versionsOpen = $state(false);
  const versions = $derived(entry.versions ?? []);
  // Why the game would skip the latest with this QuarterMaster (its min_qm or qm_features).
  const latestSkip = $derived(versions.find((v) => v.download_url === entry.download_url)?.skipped ?? null);
  // A reason that holds for every version (a mod the game no longer needs) is said once, above the list.
  const everySkip = $derived(latestSkip && versions.every((v) => v.skipped === latestSkip) ? latestSkip : null);
  // The reasons follow a mod's name and have no period: "needs QuarterMaster 3.1.0 or newer (this is 3.0.2)".
  const skipText = (name: string, why: string) => t("mods.catalog_card.skipped", { name, reason: qm(why) });
  const installVersion = (v: CatalogVersion) => {
    versionsOpen = false;
    catalog.installVersion(entry, v).catch(() => {});
  };
</script>

<article class="card" aria-labelledby="{uid}-name">
  <header class="head">
    <div class="title">
      <h3 class="name" id="{uid}-name">{entry.name}</h3>
      <span class="qm-muted owner">{entry.owner}</span>
    </div>
    {#if entry.installed}
      <Badge tone="ok">{t("mods.catalog_card.installed", { version: entry.installed_version ?? "" })}</Badge>
    {/if}
  </header>
  {#if entry.description}
    <p class="description">{entry.description}</p>
  {/if}
  <dl class="meta">
    {#if !nexus}
      <!-- The mod list has no star counts (it is not read from GitHub's API); a 0 would only mislead. -->
      {#if entry.stargazers_count > 0}<div><dt>{t("mods.catalog_card.stars")}</dt><dd>{entry.stargazers_count}</dd></div>{/if}
    {/if}
    {#if entry.latest_version}<div><dt>{t("common.version")}</dt><dd>{entry.latest_version}</dd></div>{/if}
    <!-- A release found before the mod list names it can have no date. -->
    {#if entry.updated_at}<div><dt>{t("mods.catalog_card.updated")}</dt><dd>{formatUpdated(entry.updated_at)}</dd></div>{/if}
    {#if !nexus}
      <div><dt>{t("mods.catalog_card.license")}</dt><dd>{formatLicense(entry.license)}</dd></div>
    {/if}
  </dl>
  {#if entry.topics.length > 0}
    <ul class="topics" aria-label={t("mods.catalog_card.topics")}>
      {#each entry.topics as topic (topic)}
        <li><Badge>{topic}</Badge></li>
      {/each}
    </ul>
  {/if}
  {#if latestSkip}
    <p class="skip">{skipText(entry.name, latestSkip)}</p>
  {/if}
  <footer class="actions">
    {#if nexus}
      <Button size="sm" variant="primary" onclick={() => openExternal(entry.html_url)}>{t("mods.catalog_card.open_page")}</Button>
    {:else}
      <Button size="sm" variant="ghost" onclick={() => openExternal(entry.html_url)}>{t("mods.catalog_card.open_page")}</Button>
      {#if versions.length > 1}
        <Button size="sm" variant="ghost" onclick={() => (versionsOpen = true)}>{t("mods.catalog_card.versions")}</Button>
      {/if}
      {#if entry.installed_newer}
        <Button size="sm" variant="ghost" disabled={reason !== null} onclick={() => (olderOpen = true)}>{t("mods.catalog_card.install_older_version")}</Button>
      {:else}
        <Button size="sm" variant="primary" disabled={reason !== null} onclick={install}>
          {entry.installed ? t("plan.reinstall") : t("common.install")}
        </Button>
      {/if}
      {#if reason}
        <span class="qm-muted reason">{reason}</span>
      {/if}
    {/if}
  </footer>
</article>

<ConfirmDialog
  bind:open={olderOpen}
  title={t("mods.catalog_card.older_title", { name: entry.name })}
  body={t("mods.catalog_card.older_body", { name: entry.name, version: entry.latest_version ?? "", installed: entry.installed_version ?? "" })}
  confirmLabel={entry.latest_version ? t("mods.catalog_card.install_version", { version: entry.latest_version }) : t("mods.catalog_card.install_it")}
  onconfirm={install}
/>

<Dialog
  bind:open={versionsOpen}
  title={t("mods.catalog_card.versions_title", { name: entry.name })}
  description={t("mods.catalog_card.versions_body")}
>
  {#if everySkip}<p class="skip">{skipText(entry.name, everySkip)}</p>{/if}
  <ul class="versions" aria-label={t("mods.catalog_card.versions_list", { name: entry.name })}>
    {#each versions as v (v.download_url)}
      <li class="version">
        <span class="label">
          <span class="number">{v.version}</span>
          {#if v.prerelease}<Badge tone="warn">{t("mods.catalog_card.versions_beta")}</Badge>{/if}
          {#if v.download_url === entry.download_url}<Badge>{t("mods.catalog_card.versions_latest")}</Badge>{/if}
          {#if entry.installed && v.version === entry.installed_version}<Badge tone="ok">{t("mods.catalog_card.versions_yours")}</Badge>{/if}
        </span>
        {#if v.released_at}<span class="qm-muted when">{formatUpdated(v.released_at)}</span>{/if}
        <!-- Only the latest is filled: the one recommended. Older ones and betas are framed. -->
        <Button size="sm" variant={v.download_url === entry.download_url ? "primary" : "secondary"} disabled={reason !== null} onclick={() => installVersion(v)}>
          {entry.installed && v.version === entry.installed_version ? t("plan.reinstall") : t("mods.catalog_card.install_version", { version: v.version })}
        </Button>
        {#if v.skipped && !everySkip}<p class="skip why">{skipText(`${entry.name} ${v.version}`, v.skipped)}</p>{/if}
      </li>
    {/each}
  </ul>
</Dialog>

<style>
  .versions {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .version {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-3);
    padding: var(--qm-space-2) 0;
    border-bottom: 1px solid var(--qm-border);
  }

  .version .label {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    flex: 1;
    min-width: 0;
  }

  .number {
    font-weight: 600;
  }

  .when {
    font-size: var(--qm-text-12);
  }

  .skip {
    margin: 0;
    color: var(--qm-warn);
    font-size: var(--qm-text-12);
  }

  .skip + .versions {
    margin-top: var(--qm-space-3);
  }

  /* Under its version, over the whole row. */
  .why {
    flex-basis: 100%;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-4);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    background: var(--qm-panel);
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--qm-space-2);
  }

  .title {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    margin: 0;
    font-size: var(--qm-text-14);
    font-weight: 600;
  }

  .owner,
  .reason {
    font-size: var(--qm-text-12);
  }

  .description {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  /* Facts and actions each sit behind a hairline, apart from the description and topics. */
  .meta {
    padding-top: var(--qm-space-2);
    border-top: 1px solid var(--qm-border);
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-3);
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .meta div {
    display: flex;
    gap: var(--qm-space-1);
  }

  .meta dt {
    color: var(--qm-text-muted);
  }

  .meta dd {
    margin: 0;
  }

  .topics {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .actions {
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--qm-space-2);
    margin-top: auto;
  }

  .reason {
    flex-basis: 100%;
    text-align: right;
  }
</style>
