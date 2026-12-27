<script lang="ts">
  // How a view is used, under its drawing. Folded it keeps one line; remembered for all views at once.
  // Until it was folded or opened by hand, a low window has it folded.
  import type { Snippet } from "svelte";
  import { innerHeight } from "svelte/reactivity/window";
  import { IconChevronDown, IconChevronRight } from "../../components/icons";
  import { t } from "../../lib/i18n.svelte";
  import { layout } from "../../lib/stores/layout.svelte";

  let { id, text, children }: { id?: string; text: string; children?: Snippet } = $props();
  const open = $derived(!(layout.folded["tool-help"] ?? (innerHeight.current ?? 1000) < 800));
</script>

<div class={["qm-tool-foot", "help", { open }]}>
  <button type="button" aria-expanded={open} aria-label={t("modengine.common.how")} title={t("modengine.common.how")} onclick={() => (layout.folded = { ...layout.folded, "tool-help": open })}>
    {#if open}<IconChevronDown />{:else}<IconChevronRight />{/if}
  </button>
  <div>
    {@render children?.()}
    <p {id} title={open ? undefined : text}>{text}</p>
  </div>
</div>

<style>
  .help {
    display: flex;
    gap: var(--qm-space-1);
    padding-left: var(--qm-space-1);
  }

  /* What stands before the help (a legend) is always whole; only the help scrolls. */
  .qm-tool-foot.help {
    max-height: none;
    overflow: visible;
  }

  .help > div {
    flex: 1;
    min-width: 0;
  }

  p {
    max-height: 5em;
    margin: 0;
    overflow: auto;
  }

  .help:not(.open) p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button {
    display: grid;
    flex: none;
    place-items: center;
    align-self: start;
    width: 1.6em;
    height: 1.6em;
    padding: 0;
    border: 0;
    border-radius: var(--qm-radius-sm);
    background: none;
    color: inherit;
  }

  button:hover {
    background: var(--qm-hover);
  }

  button:focus-visible {
    box-shadow: var(--qm-focus-ring);
  }
</style>
