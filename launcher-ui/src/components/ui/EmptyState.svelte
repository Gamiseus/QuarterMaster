<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    title: string;
    body: string;
    action?: Snippet;
  }

  let { title, body, action, class: className = "", ...rest }: Props = $props();
</script>

<div class={["empty", className]} {...rest}>
  <h3 class="title">{title}</h3>
  <p class="body">{body}</p>
  {#if action}
    <div class="action">{@render action()}</div>
  {/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-1);
    padding: 20px var(--qm-space-4);
  }

  .title {
    font-size: var(--qm-text-14);
  }

  .body {
    max-width: 64ch;
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
  }

  .action {
    margin-top: 10px;
  }
</style>
