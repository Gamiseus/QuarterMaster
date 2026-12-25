<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, FieldRow, KeyValueList, Section } from "../../../components/ui";
  import AutoUpdateField from "./AutoUpdateField.svelte";
  import ModColourField from "./ModColourField.svelte";
  import InstalledVersions from "./InstalledVersions.svelte";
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
  let changelogOpen = $state(false);
  const links = $derived.by(() => {
    const m = detail.manifest;
    const github = m.github && GITHUB_REPO.test(m.github) ? `https://github.com/${m.github}` : m.github;
    return [
      { label: t("mods.overview_tab.homepage"), url: m.homepage },
      { label: "GitHub", url: github },
      { label: "Nexus Mods", url: m.nexus },
    ].filter((l): l is { label: string; url: string } => isHttpsUrl(l.url));
  });
  /** The page's head says the name, the version and the authors. */
  const facts = $derived([
    ...(detail.summary.category ? [{ label: t("mods.overview_tab.category"), value: detail.summary.category }] : []),
    ...(faction
      ? [{ label: t("mods.overview_tab.faction"), value: t("mods.overview_tab.faction_text", { name: faction.name, side: factionSide(faction) }) }]
      : []),
    ...(assetsOnly ? [{ label: t("mods.overview_tab.type"), value: t("mods.overview_tab.assets_only_text") }] : []),
  ]);
  const updates = $derived(!detail.summary.is_workspace_linked && !assetsOnly);
  const coloured = $derived(detail.summary.patch_count > 0 && !assetsOnly);
</script>

<div class={["overview", { reading: readme || changelog }]}>
  <div class="col">
    {#if detail.manifest.description}
      <p class="description">{detail.manifest.description}</p>
    {/if}
    {#if facts.length > 0 || updates || coloured || links.length > 0}
      <Section title={t("common.details")}>
        {#if facts.length > 0}<KeyValueList label={t("mods.overview_tab.mod_facts")} items={facts} />{/if}
        {#if updates || coloured || links.length > 0}
          <div class={["fields", { after: facts.length > 0 }]}>
            {#if updates}<AutoUpdateField modId={detail.summary.id} />{/if}
            {#if coloured}<ModColourField modId={detail.summary.id} modName={detail.summary.name} />{/if}
            {#if links.length > 0}
              <FieldRow label={t("mods.overview_tab.links")}>
                <ul class="links" {@attach guardLinks}>
                  {#each links as link (link.label)}
                    <li><a href={link.url} rel="noopener noreferrer" data-external="">{link.label}</a></li>
                  {/each}
                </ul>
              </FieldRow>
            {/if}
          </div>
        {/if}
      </Section>
    {/if}
    {#if manyVersions}
      <InstalledVersions summary={detail.summary} />
    {/if}
    {#if !readme && !assetsOnly}<p class="qm-muted">{t("mods.overview_tab.this_mod_has_no_readme")}</p>{/if}
  </div>
  {#if readme || changelog}
    <div class="col">
      {#if readme}
        <Section title={t("mods.overview_tab.readme")}>
          {#key readme}
            <div class="markdown" {@attach guardLinks} {@attach localImages}>{@html readme}</div>
          {/key}
        </Section>
      {/if}
      {#if changelog}
        <Section title={t("mods.overview_tab.changelog")} open={changelogOpen}>
          {#snippet actions()}
            <Button size="sm" variant="ghost" aria-expanded={changelogOpen} onclick={() => (changelogOpen = !changelogOpen)}>{changelogOpen ? t("common.hide") : t("common.show")}</Button>
          {/snippet}
          <div class="markdown" {@attach guardLinks}>{@html changelog}</div>
        </Section>
      {/if}
    </div>
  {/if}
</div>

<style>
  .overview,
  .col {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-width: 0;
  }

  /* A wide page: the mod's facts on the left, its readme beside them. */
  @container (min-width: 54em) {
    .overview.reading {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: start;
    }
  }

  p {
    margin: 0;
  }

  .description {
    max-width: var(--qm-measure);
  }

  .fields {
    margin-block: -7px;
  }

  .fields.after {
    margin-top: var(--qm-space-1);
    border-top: 1px solid var(--qm-border);
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  a,
  .markdown :global(a) {
    color: var(--qm-accent-text);
  }

  .markdown {
    max-width: var(--qm-measure);
    overflow-wrap: anywhere;
  }

  .markdown > :global(:first-child) {
    margin-top: 0;
  }

  .markdown > :global(:last-child) {
    margin-bottom: 0;
  }

  .markdown :global(:is(h1, h2, h3, h4)) {
    margin: var(--qm-space-3) 0 var(--qm-space-2);
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-14);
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
    background: var(--qm-code);
  }

  .markdown :global(code) {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }
</style>
