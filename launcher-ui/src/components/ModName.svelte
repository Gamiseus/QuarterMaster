<script lang="ts">
  import { modColours } from "../lib/stores/modcolours.svelte";

  interface Props {
    /** The mod's id, for its colour. */
    id: string;
    name: string;
    class?: string;
  }

  let { id, name, class: className = "" }: Props = $props();

  const colour = $derived(modColours([id]).get(id) ?? 0);
</script>

<!-- A mod's name with its colour as a small square. -->
<span class={["mod-name", `qm-attr-${colour}`, className]}><span class="square" aria-hidden="true"></span><span class="text">{name}</span></span>

<style>
  .mod-name {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .square {
    flex: none;
    width: 0.6em;
    height: 0.6em;
    background: var(--attr, var(--qm-border-strong));
  }

  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
