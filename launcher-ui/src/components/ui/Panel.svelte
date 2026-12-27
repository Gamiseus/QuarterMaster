<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    children?: Snippet;
  }

  let { class: className = "", children, ...rest }: Props = $props();
</script>

<div class={["panel", className]} {...rest}>
  {@render children?.()}
</div>

<style>
  .panel {
    position: relative;
    padding: var(--qm-space-4);
    border: 1px solid var(--qm-edge);
    background: var(--qm-panel);
  }
</style>
