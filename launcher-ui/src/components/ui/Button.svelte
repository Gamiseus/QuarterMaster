<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends HTMLButtonAttributes {
    variant?: "primary" | "secondary" | "ghost" | "danger";
    size?: "sm" | "md";
    children?: Snippet;
  }

  let {
    variant = "secondary",
    size = "md",
    disabled = false,
    type = "button",
    class: className = "",
    children,
    ...rest
  }: Props = $props();
</script>

<button class={["btn", `variant-${variant}`, `size-${size}`, className]} {type} {disabled} {...rest}>
  {@render children?.()}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    line-height: 1.2;
    white-space: nowrap;
    transition: background var(--qm-dur-fast) var(--qm-ease);
  }

  .size-md {
    min-height: var(--qm-row-h);
    padding: var(--qm-space-1) var(--qm-space-3);
  }

  .size-sm {
    min-height: calc(var(--qm-row-h) - var(--qm-space-1));
    padding: 0 var(--qm-space-2);
    font-size: var(--qm-text-12);
  }

  .btn:hover:not(:disabled) {
    background: color-mix(in oklab, var(--qm-raised), var(--qm-text) 12%);
  }

  .variant-primary {
    background: var(--qm-accent);
    color: var(--qm-accent-contrast);
  }

  .variant-primary:hover:not(:disabled) {
    background: color-mix(in oklab, var(--qm-accent), var(--qm-accent-contrast) 14%);
  }

  .variant-ghost {
    background: transparent;
    color: var(--qm-text-muted);
  }

  .variant-ghost:hover:not(:disabled),
  .variant-ghost:is([aria-pressed="true"], [aria-expanded="true"]) {
    background: var(--qm-raised);
    color: var(--qm-text);
  }

  .variant-danger {
    color: var(--qm-danger);
  }

  .btn:disabled {
    opacity: 0.5;
  }
</style>
