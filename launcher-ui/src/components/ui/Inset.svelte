<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    children?: Snippet;
  }

  let { class: className = "", children, ...rest }: Props = $props();
</script>

<!-- A filled patch for nested content (a code snippet, a list of files); no edge, as it stands inside a box. -->
<div class={["qm-inset", className]} {...rest}>
  {@render children?.()}
</div>

<style>
  .qm-inset {
    padding: var(--qm-space-3);

    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
  }
</style>
