<script lang="ts">
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    lines?: number;
  }

  let { lines = 3, class: className = "", ...rest }: Props = $props();
</script>

<div class={["skeleton", className]} aria-hidden="true" {...rest}>
  {#each { length: lines } as _, i (i)}
    <span class="line"></span>
  {/each}
</div>

<style>
  .skeleton {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .line {
    display: block;
    height: var(--qm-space-3);
    border-radius: 2px;
    background: var(--qm-raised);
    opacity: 0.6;
  }

  .line:last-child {
    width: 60%;
  }
</style>
