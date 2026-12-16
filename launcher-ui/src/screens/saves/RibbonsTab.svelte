<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { EmptyState } from "../../components/ui";
  import type { SaveSummary } from "../../lib/bindings";
  import { saves } from "../../lib/stores/saves.svelte";
  import SpriteImage from "./SpriteImage.svelte";

  interface Props {
    summary: SaveSummary;
  }

  let { summary }: Props = $props();

  $effect(() => untrack(() => saves.loadRibbons()));

  const ribbons = $derived(
    summary.ribbons.map((id) => {
      const info = saves.ribbons?.get(id);
      return { id, name: info?.name ?? t("saves.ribbons_tab.ribbon", { id }), description: info?.description ?? "" };
    }),
  );
</script>

{#if ribbons.length === 0}
  <EmptyState title={t("saves.ribbons_tab.no_ribbons_yet")} body={t("saves.ribbons_tab.empty_text")} />
{:else}
  <ul class="grid" aria-label={t("saves.ribbons_tab.ribbons")}>
    {#each ribbons as r (r.id)}
      <li class="ribbon">
        <SpriteImage kind="ribbon" id={r.id} alt={r.name} class="image" />
        <span class="name">{r.name}</span>
        {#if r.description}<span class="qm-muted desc">{qm(r.description)}</span>{/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--qm-detail-w) * 0.5), 1fr));
    gap: var(--qm-space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ribbon {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--qm-space-1);
    padding: var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    text-align: center;
  }

  .ribbon :global(.image) {
    width: 96px;
    height: 32px;
  }

  .name {
    font-size: var(--qm-text-13);
    font-weight: 600;
  }

  .desc {
    font-size: var(--qm-text-12);
  }
</style>
