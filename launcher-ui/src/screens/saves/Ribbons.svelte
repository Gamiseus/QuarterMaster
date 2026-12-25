<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Section } from "../../components/ui";
  import type { SaveSummary } from "../../lib/bindings";
  import { saves } from "../../lib/stores/saves.svelte";
  import SpriteImage from "./SpriteImage.svelte";

  interface Props {
    summary: SaveSummary;
  }

  let { summary }: Props = $props();

  $effect(() => untrack(() => saves.loadRibbons()));

  let others = $state(false);
  const info = (id: number) => {
    const r = saves.ribbons?.get(id);
    return { id, name: r?.name ?? t("saves.ribbons_tab.ribbon", { id }), description: r?.description ?? "" };
  };
  const earned = $derived(summary.ribbons.map(info));
  const missing = $derived([...(saves.ribbons?.keys() ?? [])].filter((id) => !summary.ribbons.includes(id)).map(info));
</script>

{#snippet list(ribbons: ReturnType<typeof info>[], label: string, dim: boolean)}
  <ul class={{ dim }} aria-label={label}>
    {#each ribbons as r (r.id)}
      <li>
        <SpriteImage kind="ribbon" id={r.id} alt={r.name} class="image" />
        <span class="words">
          <span class="name">{r.name}</span>
          {#if r.description}<span class="qm-muted desc">{qm(r.description)}</span>{/if}
        </span>
      </li>
    {/each}
  </ul>
{/snippet}

<Section title={t("saves.slot_detail.ribbons")}>
  {#snippet actions()}
    {#if missing.length > 0}
      <Button size="sm" variant="ghost" aria-expanded={others} onclick={() => (others = !others)}>
        {others ? t("saves.ribbons_tab.hide_others") : t("saves.ribbons_tab.show_others")}
      </Button>
    {/if}
  {/snippet}
  {#if earned.length === 0}
    <p class="qm-muted">{t("saves.ribbons_tab.empty_text")}</p>
  {:else}
    {@render list(earned, t("saves.ribbons_tab.ribbons"), false)}
  {/if}
  {#if others}{@render list(missing, t("saves.ribbons_tab.not_earned"), true)}{/if}
</Section>

<style>
  p {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 19em), 1fr));
    gap: var(--qm-space-2) var(--qm-space-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-3);
  }

  li :global(.image) {
    flex: none;
    width: 72px;
    height: 24px;
  }

  .dim :global(.image) {
    filter: grayscale(1);
    opacity: 0.45;
  }

  .words {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-size: var(--qm-text-13);
  }

  .desc {
    font-size: var(--qm-text-12);
  }
</style>
