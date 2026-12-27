<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import StatusIcon from "../StatusIcon.svelte";

  interface Props extends HTMLAttributes<HTMLSpanElement> {
    tone?: "ok" | "warn" | "danger" | "info" | "neutral" | "accent";
    /** Status tones show their shape before the text; false hides it (tight spots only). */
    icon?: boolean;
    children?: Snippet;
  }

  let { tone = "neutral", icon = true, class: className = "", children, ...rest }: Props = $props();

  const status = $derived(tone === "ok" || tone === "warn" || tone === "danger" || tone === "info" ? tone : null);
</script>

<span class={["badge", `tone-${tone}`, className]} {...rest}
  >{#if status && icon}<StatusIcon tone={status} class="badge-icon" />{/if}{@render children?.()}</span
>

<style>
  /* A state is words in its colour, without a box. */
  .badge {
    --tone: var(--qm-text-muted);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--tone);
    font-size: var(--qm-text-12);
    line-height: 1.5;
    white-space: nowrap;
  }

  .tone-warn {
    --tone: var(--qm-warn);
  }

  .tone-danger {
    --tone: var(--qm-danger);
  }

  .tone-accent {
    --tone: var(--qm-text);
  }

  .badge :global(.badge-icon) {
    flex: none;
    width: 1.05em;
    height: 1.05em;
    stroke-width: 2;
  }

  /* The shapes are for when colour cannot be told apart, or is not enough. */
  :global(:root:not([data-cvd]):not([data-contrast])) .badge :global(.badge-icon) {
    display: none;
  }
</style>
