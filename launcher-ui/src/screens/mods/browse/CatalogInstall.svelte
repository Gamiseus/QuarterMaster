<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, ConfirmDialog } from "../../../components/ui";
  import type { CatalogEntry } from "../../../lib/bindings";
  import { openExternal } from "../../../lib/external";
  import { catalog } from "../../../lib/stores/catalog.svelte";
  import { installs } from "../../../lib/stores/installs.svelte";

  interface Props {
    entry: CatalogEntry;
    /** The one filled button, on a page that lies over the list; a row's is quiet. */
    primary?: boolean;
  }

  let { entry, primary = false }: Props = $props();

  const reason = $derived(entry.download_url ? installs.blockReason() : t("mods.catalog_card.no_download"));
  // The list can name an older release than the one installed (the site has not caught up yet).
  let olderOpen = $state(false);
  const install = () => catalog.install(entry).catch(() => {});
</script>

{#if entry.source_type === "NexusMods"}
  <Button size={primary ? "md" : "sm"} variant={primary ? "primary" : "secondary"} onclick={() => openExternal(entry.html_url)}>{t("mods.catalog_card.open_page")}</Button>
{:else if !primary && !entry.download_url}
  <span class="qm-muted none">{reason}</span>
{:else if entry.installed_newer}
  <Button size={primary ? "md" : "sm"} variant={primary ? "secondary" : "ghost"} disabled={reason !== null} title={reason ?? undefined} onclick={() => (olderOpen = true)}>
    {t("mods.catalog_card.install_older_version")}
  </Button>
{:else}
  <Button
    size={primary ? "md" : "sm"}
    variant={entry.installed ? (primary ? "secondary" : "ghost") : primary ? "primary" : "secondary"}
    disabled={reason !== null}
    title={reason ?? undefined}
    onclick={install}
  >
    {entry.installed ? t("plan.reinstall") : t("common.install")}
  </Button>
{/if}
{#if primary && reason}<span class="qm-muted none">{reason}</span>{/if}

<ConfirmDialog
  bind:open={olderOpen}
  title={t("mods.catalog_card.older_title", { name: entry.name })}
  body={t("mods.catalog_card.older_body", { name: entry.name, version: entry.latest_version ?? "", installed: entry.installed_version ?? "" })}
  confirmLabel={entry.latest_version ? t("mods.catalog_card.install_version", { version: entry.latest_version }) : t("mods.catalog_card.install_it")}
  onconfirm={install}
/>

<style>
  .none {
    font-size: var(--qm-text-12);
  }
</style>
