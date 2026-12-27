<script lang="ts">
  // One place of a text as it was and as it is.
  import { t } from "../../lib/i18n.svelte";
  import type { Change } from "../../lib/engine/changes";

  /** More lines of one place than this are only counted. */
  const LINES = 12;

  interface Props {
    change: Change;
    /** The lines left out can be opened: not where all of it is a button already. */
    opens?: boolean;
  }

  let { change: c, opens = false }: Props = $props();
  let all = $state(false);
  const most = $derived(all ? Infinity : LINES);
</script>

{#snippet more(count: number)}
  {#if opens}<button type="button" class="more" onclick={() => (all = true)}>{t("modengine.changes.more_lines", { count })}</button>
  {:else}<span class="more">{t("modengine.changes.more_lines", { count })}</span>{/if}
{/snippet}

<span class="code">
  {#each c.was.slice(0, most) as l, i (i)}<span class="was"><span class="sign" aria-hidden="true">-</span>{l}</span>{/each}
  {#if c.was.length > most}{@render more(c.was.length - LINES)}{/if}
  {#each c.now.slice(0, most) as l, i (i)}<span class="now"><span class="sign" aria-hidden="true">+</span>{l}</span>{/each}
  {#if c.now.length > most}{@render more(c.now.length - LINES)}{/if}
</span>

<style>
  .code {
    display: block;
    min-width: 0;
  }

  .was,
  .now,
  .more {
    display: block;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .sign {
    display: inline-block;
    width: 2ch;
  }

  .was {
    background: color-mix(in srgb, var(--qm-danger) 12%, transparent);
  }

  .now {
    background: color-mix(in srgb, var(--qm-ok) 14%, transparent);
  }

  .more {
    color: var(--qm-text-muted);
  }

  button.more {
    padding: 0 2ch;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
