<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    value?: string;
    tabs: { value: string; label: string }[];
    /** Renders the panel body for one tab value. */
    content: Snippet<[string]>;
    class?: string;
    /** Fill the parent's height: the active panel takes the space under the tab list. */
    fill?: boolean;
  }

  let { value = $bindable(), tabs, content, class: className = "", fill = false }: Props = $props();

  const uid = $props.id();
  // Tab order reaches the selected tab, or the first while none is selected.
  const focusIndex = $derived(Math.max(0, tabs.findIndex((tab) => tab.value === value)));

  /** Arrow keys move along the list (wrapping), Home and End jump to the ends; the tab gets focus and opens. */
  function onkeydown(e: KeyboardEvent, i: number) {
    const last = tabs.length - 1;
    const next =
      e.key === "ArrowRight" ? (i === last ? 0 : i + 1)
      : e.key === "ArrowLeft" ? (i === 0 ? last : i - 1)
      : e.key === "Home" ? 0
      : e.key === "End" ? last
      : -1;
    if (next < 0) return;
    e.preventDefault();
    value = tabs[next].value;
    ((e.currentTarget as HTMLElement).parentElement?.children[next] as HTMLElement | undefined)?.focus();
  }
</script>

<div class={["qm-tabs", { "qm-tabs-fill": fill }, className]}>
  <div class="qm-tab-list" role="tablist" aria-orientation="horizontal">
    {#each tabs as tab, i (tab.value)}
      <button
        type="button"
        role="tab"
        class="qm-tab"
        id="{uid}-tab-{i}"
        aria-selected={value === tab.value}
        aria-controls="{uid}-panel-{i}"
        tabindex={i === focusIndex ? 0 : -1}
        onclick={() => (value = tab.value)}
        onkeydown={(e) => onkeydown(e, i)}
      >
        {tab.label}
      </button>
    {/each}
  </div>
  {#each tabs as tab, i (tab.value)}
    <div class="qm-tab-panel" role="tabpanel" id="{uid}-panel-{i}" aria-labelledby="{uid}-tab-{i}" tabindex="0" hidden={value !== tab.value}>
      {#if value === tab.value}
        {@render content(tab.value)}
      {/if}
    </div>
  {/each}
</div>

<style>
  :global(.qm-tabs) {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  :global(.qm-tabs-fill) {
    flex: 1;
    min-height: 0;
  }

  /* Only the active panel: the others are hidden with the hidden attribute, which display would override. */
  :global(.qm-tabs-fill > .qm-tab-panel:not([hidden])) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  :global(.qm-tab-list) {
    flex: none;
    display: flex;
    gap: var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
  }

  :global(.qm-tab) {
    margin-bottom: -1px;
    padding: var(--qm-space-2) var(--qm-space-4);
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
    transition:
      color var(--qm-dur-fast) var(--qm-ease),
      border-color var(--qm-dur-fast) var(--qm-ease);
  }

  :global(.qm-tab:hover) {
    color: var(--qm-text);
  }

  :global(.qm-tab[aria-selected="true"]) {
    border-bottom-color: var(--qm-accent);
    color: var(--qm-text);
  }
</style>
