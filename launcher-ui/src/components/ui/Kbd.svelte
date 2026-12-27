<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLElement> {
    children?: Snippet;
  }

  let { class: className = "", children, ...rest }: Props = $props();
</script>

<kbd class={["kbd", className]} {...rest}>{@render children?.()}</kbd>

<style>
  .kbd {
    display: inline-block;
    min-width: var(--qm-kbd-min);
    padding: 1px 6px;
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-12);
    line-height: 1.4;
    text-align: center;
  }
</style>
