<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Badge, Select, TextField } from "../../../components/ui";
  import type { FileStat } from "../../../lib/bindings";

  interface Props {
    stats: FileStat[];
    selected: string | null;
    modNames: Record<string, string>;
    onselect: (file: string) => void;
    /** Only files this mod touches ("" for all). */
    modFilter?: string;
    /** No room for a list beside the code: the files are a drop-down. */
    compact?: boolean;
  }

  let { stats, selected, modNames, onselect, modFilter = $bindable(""), compact = false }: Props = $props();

  /** A short list needs no search. */
  const FIND_FROM = 12;
  let text = $state("");

  const name = (m: string) => modNames[m] ?? m;
  const modItems = $derived([
    { value: "", label: t("mods.file_list.all_mods") },
    ...[...new Set(stats.flatMap((s) => s.mods))].sort((a, b) => name(a).localeCompare(name(b))).map((m) => ({ value: m, label: name(m) })),
  ]);
  const query = $derived(stats.length > FIND_FROM ? text.trim().toLowerCase() : "");
  const shown = $derived(
    stats.filter(
      (s) =>
        (!modFilter || s.mods.includes(modFilter)) &&
        (!query || s.target_file.toLowerCase().includes(query) || s.mods.some((m) => name(m).toLowerCase().includes(query))),
    ),
  );

  /** A file in the drop-down, with what is wrong in it. */
  function option(s: FileStat): string {
    const wrong = [
      ...(s.conflicts > 0 ? [t("components.health_summary.conflicts", { count: s.conflicts })] : []),
      ...(s.broken > 0 ? [t("mods.file_list.broken", { count: s.broken })] : []),
    ];
    return wrong.length > 0 ? `${s.target_file} (${wrong.join(", ")})` : s.target_file;
  }
</script>

{#if compact}
  <div class="compact">
    <Select
      label={t("mods.file_list.changed_files")}
      hideLabel
      items={shown.map((s) => ({ value: s.target_file, label: option(s) }))}
      bind:value={() => selected ?? "", (v) => onselect(v)}
    />
    <Select label={t("mods.file_list.show_files_changed_by")} hideLabel items={modItems} bind:value={modFilter} />
  </div>
{:else}
  <div class="file-list">
    <div class="top">
      {#if stats.length > FIND_FROM}
        <TextField label={t("mods.file_list.find")} hideLabel placeholder={t("mods.file_list.find")} bind:value={text} />
      {/if}
      <Select label={t("mods.file_list.show_files_changed_by")} items={modItems} bind:value={modFilter} />
    </div>
    {#if shown.length === 0}
      <p class="qm-muted none">{t("mods.file_list.no_files_match")}</p>
    {:else}
      <ul aria-label={t("mods.file_list.changed_files")}>
        {#each shown as s (s.target_file)}
          <li>
            <button
              type="button"
              class={["file", { selected: s.target_file === selected }]}
              aria-current={s.target_file === selected ? "true" : undefined}
              onclick={() => onselect(s.target_file)}
            >
              <span class="path">{s.target_file}</span>
              <span class="meta">
                <span>{t("mods.file_list.patches", { count: s.patches })}, {t("mods.file_list.mods", { count: s.mods.length })}</span>
                {#if s.conflicts > 0}<Badge tone="warn">{t("components.health_summary.conflicts", { count: s.conflicts })}</Badge>{/if}
                {#if s.broken > 0}<Badge tone="danger">{t("mods.file_list.broken", { count: s.broken })}</Badge>{/if}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .file-list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-band);
  }

  .compact {
    display: flex;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-4);
  }

  .compact > :global(*) {
    flex: 1 1 0;
    min-width: 0;
  }

  .compact > :global(:first-child) {
    flex-grow: 2;
  }

  .none {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-4);
    font-size: var(--qm-text-13);
  }

  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .file {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    width: 100%;
    padding: 6px var(--qm-space-3);
    border: 0;
    border-bottom: 1px solid var(--qm-border);
    background: none;
    color: var(--qm-text);
    font: inherit;
    text-align: left;
  }

  .file:hover {
    background: var(--qm-hover);
  }

  .file.selected {
    background: var(--qm-raised);
  }

  .file:focus-visible {
    outline: none;
    box-shadow: inset var(--qm-focus-ring);
  }

  .path {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-3);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
