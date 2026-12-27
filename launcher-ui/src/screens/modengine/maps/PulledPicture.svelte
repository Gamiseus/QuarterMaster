<script lang="ts">
  // What is being pulled onto the map or a group, beside the pointer; faint where it can't be let go.
  import { pull } from "./pull.svelte";

  const fits = $derived(pull.now?.over?.closest(`[data-takes~="${"piece" in pull.now.what ? "piece" : "group"}"]`));
</script>

{#if pull.now}
  <div class={["pulled", { faint: !fits }]} popover="manual" aria-hidden="true" style:left={`${pull.now.x + 12}px`} style:top={`${pull.now.y + 12}px`} {@attach (el) => (el as HTMLElement).showPopover()}>
    {#if pull.now.picture}<img src={pull.now.picture} alt="" />{/if}
    <span>{pull.now.label}</span>
  </div>
{/if}

<style>
  .pulled {
    position: fixed;
    inset: auto;
    flex-direction: column;
    align-items: center;
    margin: 0;
    padding: var(--qm-space-1);
    border: 1px solid var(--qm-accent);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    color: var(--qm-text);
    font-size: var(--qm-text-12);
    pointer-events: none;
  }

  .pulled:popover-open {
    display: flex;
  }

  .faint {
    border-color: var(--qm-border);
    opacity: 0.6;
  }

  img {
    max-width: calc(var(--qm-text-13) * 5);
    max-height: calc(var(--qm-text-13) * 5);
    object-fit: contain;
  }
</style>
