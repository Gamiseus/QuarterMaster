<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    tone: "info" | "warn" | "danger";
    title?: string;
    children: Snippet;
    action?: Snippet;
    class?: string;
  }

  let { tone, title, children, action, class: className = "" }: Props = $props();
</script>

<div class={["callout", `tone-${tone}`, className]} role="note">
  <div class="content">
    {#if title}
      <p class="title">{title}</p>
    {/if}
    <div class="body">{@render children()}</div>
  </div>
  {#if action}
    <div class="action">{@render action()}</div>
  {/if}
</div>

<style>
  .callout {
    --tone: var(--qm-text);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2) var(--qm-space-4);
    padding: 10px var(--qm-space-4);
    border: 1px solid var(--qm-edge);
    background: var(--qm-field);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
  }

  .tone-warn {
    --tone: var(--qm-warn);
  }

  .tone-danger {
    --tone: var(--qm-danger);
  }

  .content {
    display: flex;
    flex: 1 1 18em;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .title {
    margin: 0;
    color: var(--tone);
    font-weight: 600;
  }

  .body :global(p) {
    margin: 0;
  }

  .action {
    flex: none;
  }
</style>
