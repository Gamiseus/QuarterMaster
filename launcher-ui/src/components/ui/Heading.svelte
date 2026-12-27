<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLHeadingElement> {
    level: 1 | 2 | 3;
    children?: Snippet;
  }

  let { level, class: className = "", children, ...rest }: Props = $props();
</script>

<svelte:element this={`h${level}`} class={["heading", `level-${level}`, className]} {...rest}>
  {@render children?.()}
</svelte:element>

<style>
  .level-1 {
    font-family: var(--qm-font-display);
    font-size: var(--qm-text-20);
    line-height: 1.25;
  }

  .level-2 {
    font-size: var(--qm-text-14);
  }

  .level-3 {
    font-size: var(--qm-text-13);
  }
</style>
