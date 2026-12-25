<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import FileViewDialog from "../../../components/FileViewDialog.svelte";
  import { Badge, Section } from "../../../components/ui";
  import type { AssetFile } from "../../../lib/bindings";
  import { assetSummary, groupAssetFiles } from "../../../lib/modlist/assets";

  interface Props {
    files: AssetFile[];
    /** The mod the files belong to; with it each file can be viewed. */
    modId?: string;
    modName?: string;
  }

  let { files, modId, modName }: Props = $props();

  let viewOpen = $state(false);
  let viewPath = $state("");
  function view(path: string) {
    viewPath = path;
    viewOpen = true;
  }

  /** Folders with more files than this start collapsed. */
  const OPEN_LIMIT = 40;

  const groups = $derived(groupAssetFiles(files));
  const unknown = $derived(files.some((f) => f.overrides_vanilla === null));
</script>

<Section title={t("mods.asset_files.files")} description={assetSummary(files)}>
  {#if unknown}
    <p class="qm-muted note">{t("mods.asset_files.which_files_replace_the_game")}</p>
  {/if}
  {#each groups as g (g.folder)}
    <details class="group" open={g.files.length <= OPEN_LIMIT}>
      <summary><span class="folder">{g.folder === "" ? "assets" : `assets/${g.folder}`}</span> <span class="qm-muted">{g.files.length}</span></summary>
      <ul aria-label={t("mods.asset_files.files_in", { folder: g.folder === "" ? "assets" : g.folder })}>
        {#each g.files as f (f.path)}
          <li>
            {#if modId}
              <button type="button" class="name link" aria-label={t("mods.assets_view.view_label", { name: f.name })} onclick={() => view(f.path)}>{f.name}</button>
            {:else}
              <span class="name">{f.name}</span>
            {/if}
            {#if f.overrides === true}
              <!-- Plain tones: replacing the game's files is what these mods are for, not a warning. -->
              <Badge tone="accent">{t("mods.asset_files.overrides")}</Badge>
            {:else if f.overrides === false}
              <Badge>{t("mods.asset_files.adds")}</Badge>
            {/if}
          </li>
        {/each}
      </ul>
    </details>
  {/each}
</Section>

{#if modId}
  <FileViewDialog
    bind:open={viewOpen}
    title={viewPath.split("/").pop() ?? viewPath}
    files={[{ source: modId, path: viewPath, label: modName ?? modId }]}
  />
{/if}

<style>
  /* A file name that opens the file: plain text until hovered. */
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .link:hover {
    color: var(--qm-accent-text);
    text-decoration: underline;
  }

  .link:focus-visible {
    outline: none;
    box-shadow: var(--qm-focus-ring);
  }

  .note {
    margin: 0 0 var(--qm-space-2);
  }

  .group + .group {
    margin-top: var(--qm-space-2);
  }

  summary {
    cursor: pointer;
  }

  .folder {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  ul {
    margin: var(--qm-space-1) 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-2);
    border-top: 1px solid var(--qm-border);
  }

  .name {
    min-width: 0;
    overflow-wrap: anywhere;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }
</style>
