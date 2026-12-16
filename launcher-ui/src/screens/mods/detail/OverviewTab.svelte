<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, KeyValueList } from "../../../components/ui";
  import { engine } from "../../../lib/stores/engine.svelte";
  import AssetFiles from "./AssetFiles.svelte";
  import AutoUpdateField from "./AutoUpdateField.svelte";
  import ModColourField from "./ModColourField.svelte";
  import InstalledVersions from "./InstalledVersions.svelte";
  import ModFiles from "./ModFiles.svelte";
  import { call } from "../../../lib/api";
  import { commands, type ModDetail } from "../../../lib/bindings";
  import { guardLinks, isHttpsUrl } from "../../../lib/external";
  import { renderMarkdown, showLocalImages } from "../../../lib/markdown";
  import { factionSide } from "../../../lib/modlist/status";

  interface Props {
    detail: ModDetail;
  }

  let { detail }: Props = $props();

  const assetsOnly = $derived(detail.summary.kind === "assets");
  const faction = $derived(detail.summary.faction);
  /** Several real copies: each is listed and can be removed. */
  const manyVersions = $derived(detail.summary.installed_versions.length > 1 && !detail.summary.is_workspace_linked);

  const GITHUB_REPO = /^[\w.-]+\/[\w.-]+$/;

  const readme = $derived(detail.readme_md ? renderMarkdown(detail.readme_md) : null);
  const changelog = $derived(detail.changelog_md ? renderMarkdown(detail.changelog_md) : null);
  // A picture the mod's folder does not have stays a link: no error is shown.
  const localImages = $derived(
    showLocalImages((path) =>
      call(commands.modReadmeImage(detail.summary.id, path), { expect: ["not_found", "invalid_input", "io"] }).catch(() => null),
    ),
  );
  const authors = $derived(detail.summary.authors.length > 0 ? detail.summary.authors.join(", ") : t("mods.overview_tab.unknown"));
  const links = $derived.by(() => {
    const m = detail.manifest;
    const github = m.github && GITHUB_REPO.test(m.github) ? `https://github.com/${m.github}` : m.github;
    return [
      { label: t("mods.overview_tab.homepage"), url: m.homepage },
      { label: "GitHub", url: github },
      { label: "Nexus Mods", url: m.nexus },
    ].filter((l): l is { label: string; url: string } => isHttpsUrl(l.url));
  });
</script>

<div class="overview">
  <div class="facts">
  {#if detail.manifest.description}
    <p class="description">{detail.manifest.description}</p>
  {/if}
  <KeyValueList
    label={t("mods.overview_tab.mod_facts")}
    items={[
      { label: t("mods.overview_tab.authors"), value: authors },
      ...(detail.summary.category ? [{ label: t("mods.overview_tab.category"), value: detail.summary.category }] : []),
      ...(faction
        ? [{ label: t("mods.overview_tab.faction"), value: t("mods.overview_tab.faction_text", { name: faction.name, side: factionSide(faction) }) }]
        : []),
      ...(assetsOnly
        ? [{ label: t("mods.overview_tab.type"), value: t("mods.overview_tab.assets_only_text") }]
        : manyVersions
          ? []
          : [{ label: t("mods.overview_tab.installed_version"), value: detail.summary.installed_versions.join(", ") || detail.summary.version }]),
    ]}
  />
  {#if manyVersions}
    <InstalledVersions summary={detail.summary} />
  {/if}
  {#if !detail.summary.is_workspace_linked && !assetsOnly}
    <AutoUpdateField modId={detail.summary.id} />
  {/if}
  {#if detail.summary.patch_count > 0 && !assetsOnly}
    <ModColourField modId={detail.summary.id} modName={detail.summary.name} />
  {/if}
  {#if links.length > 0}
    <ul class="links" {@attach guardLinks}>
      {#each links as link (link.label)}
        <li><a href={link.url} rel="noopener noreferrer" data-external="">{link.label}</a></li>
      {/each}
    </ul>
  {/if}
  {#if detail.asset_files.length > 0 && assetsOnly}
    <AssetFiles files={detail.asset_files} modId={detail.summary.id} modName={detail.summary.name} />
  {/if}
  <div class="engine">
    <Button size="sm" onclick={() => engine.openMod(detail.summary, detail.summary.is_workspace_linked).catch(() => {})}>
      {detail.summary.is_workspace_linked ? t("mods.overview_tab.edit_engine") : t("mods.overview_tab.open_engine")}
    </Button>
  </div>
  </div>
  <div class="read">
  {#if readme}
    {#key readme}
      <div class="markdown" {@attach guardLinks} {@attach localImages}>{@html readme}</div>
    {/key}
  {:else if !assetsOnly}
    <p class="qm-muted">{t("mods.overview_tab.this_mod_has_no_readme")}</p>
  {/if}
  {#if detail.asset_files.length > 0 && !assetsOnly}
    <AssetFiles files={detail.asset_files} modId={detail.summary.id} modName={detail.summary.name} />
  {/if}
  {#if changelog}
    <details class="changelog">
      <summary>{t("mods.overview_tab.changelog")}</summary>
      <div class="markdown" {@attach guardLinks}>{@html changelog}</div>
    </details>
  {/if}
  </div>
  {#if !assetsOnly}
    <!-- Under the facts when the panel is wide, after the readme when it is narrow. -->
    <div class="files">
      <ModFiles modId={detail.summary.id} modName={detail.summary.name} version={detail.summary.version} />
    </div>
  {/if}
</div>

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .facts,
  .read,
  .files {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-width: 0;
    max-width: var(--qm-measure);
  }

  /* A wide panel (the tab body is the container): the mod's facts on the left, its readme beside them. */
  @container (min-width: 900px) {
    .overview {
      display: grid;
      grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
      /* A readme longer than the left column gives its extra height to the last row. */
      grid-template-rows: auto 1fr;
      gap: var(--qm-space-4) var(--qm-space-6);
      align-items: start;
    }

    .files {
      grid-column: 1;
      grid-row: 2;
      padding-top: var(--qm-space-4);
      border-top: 1px solid var(--qm-border);
    }

    .read {
      grid-column: 2;
      grid-row: 1 / span 2;
      padding-left: var(--qm-space-6);
      border-left: 1px solid var(--qm-border);
    }

    .read > :global(:first-child) {
      margin-top: 0;
    }
  }

  .description {
    margin: 0;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  a,
  .markdown :global(a) {
    color: var(--qm-accent-text);
  }

  .markdown {
    overflow-wrap: anywhere;
  }

  .markdown :global(:is(h1, h2, h3, h4)) {
    margin: var(--qm-space-3) 0 var(--qm-space-2);
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-14);
    letter-spacing: normal;
    text-transform: none;
  }

  .markdown :global(:is(p, ul, ol)) {
    margin: 0 0 var(--qm-space-2);
  }

  .markdown :global(:is(ul, ol)) {
    padding-left: var(--qm-space-5);
  }

  .markdown :global(img) {
    max-width: 100%;
    height: auto;
  }

  .markdown :global(pre) {
    overflow-x: auto;
    padding: var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .markdown :global(code) {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .changelog summary {
    cursor: pointer;
    color: var(--qm-text-muted);
  }

  .changelog[open] summary {
    margin-bottom: var(--qm-space-2);
  }
</style>
