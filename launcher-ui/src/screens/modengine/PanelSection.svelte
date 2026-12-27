<script lang="ts">
  // One section of a panel at the right: its name on a band that folds it, then its content.
  import type { Snippet } from "svelte";
  import { IconChevronDown, IconChevronRight } from "../../components/icons";
  import { layout } from "../../lib/stores/layout.svelte";

  interface Props {
    title: string;
    /** Under what name its fold is remembered. */
    id: string;
    /** Controls at the right of its band. */
    actions?: Snippet;
    children: Snippet;
    /** Rows reach from edge to edge: no space around the content. */
    flush?: boolean;
  }

  let { title, id, actions, children, flush = false }: Props = $props();
  const open = $derived(!layout.folded[id]);
</script>

<section class="section" aria-label={title}>
  <header class="qm-band">
    <button type="button" class="fold" aria-expanded={open} onclick={() => (layout.folded = { ...layout.folded, [id]: open })}>
      {#if open}<IconChevronDown />{:else}<IconChevronRight />{/if}
      <h3>{title}</h3>
    </button>
    {@render actions?.()}
  </header>
  {#if open}<div class={["in", { flush }]}>{@render children()}</div>{/if}
</section>

<style>
  .section {
    flex: none;
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }

  header {
    position: sticky;
    top: 0;
    z-index: 2;
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
  }

  .fold {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
  }

  .fold :global(.qm-icon) {
    flex: none;
  }

  h3 {
    font-size: var(--qm-text-13);
  }

  .in {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-3) var(--qm-space-3);
  }

  .in.flush {
    gap: 0;
    padding: 0;
  }

  .in :global(p) {
    margin: 0;
  }
</style>
