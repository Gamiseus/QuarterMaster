<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { jobs } from "../lib/stores/jobs.svelte";
  import { sidebar } from "../lib/stores/sidebar.svelte";
  import { isPlain, toasts, type Toast, type ToastAction } from "../lib/stores/toasts.svelte";
  import { IconClose } from "./icons";
  import { Badge, Button, IconButton, ProgressBar } from "./ui";

  /** Whether the window has a line of its own for plain messages. */
  let { line = false }: { line?: boolean } = $props();

  const shown = $derived(line ? toasts.items.filter((x) => !isPlain(x)) : toasts.items);
  const KIND = $derived({ info: t("settings.appearance_card.sample_info"), error: t("modengine.common.error"), progress: t("toasts.working") });

  function jobOf(toast: Toast) {
    return toast.tone === "progress" ? jobs.list.find((j) => j.id === toast.jobId) : undefined;
  }

  // Toasts show above open dialogs, which sit in the browser's top layer: the list is a manual popover there,
  // shown again each time a dialog opens so it stays on top. jsdom has no popovers; tests get a plain list.
  const topLayer = "showPopover" in HTMLElement.prototype;
  let list = $state<HTMLElement | null>(null);

  $effect(() => {
    const el = list;
    if (!el || !topLayer) return;
    const raise = () => {
      if (el.matches(":popover-open")) el.hidePopover();
      el.showPopover();
    };
    raise();
    const dialogs = new MutationObserver((changes) => {
      if (changes.some((c) => c.target instanceof HTMLDialogElement && c.target.open)) raise();
    });
    dialogs.observe(document.body, { subtree: true, attributeFilter: ["open"] });
    return () => dialogs.disconnect();
  });
</script>

{#snippet buttons(toast: Toast, actions: ToastAction[])}
  {#each actions as action, i (i)}
    <Button
      size="sm"
      onclick={() => {
        toasts.dismiss(toast.id);
        action.run();
      }}>{action.label}</Button
    >
  {/each}
{/snippet}

<div class={["toasts", { floating: sidebar.folded }]} bind:clientHeight={() => toasts.height, (h) => (toasts.height = h)} popover={topLayer ? "manual" : undefined} bind:this={list} aria-live="polite">
  {#each shown as toast (toast.id)}
    {@const actions = [...(toast.action ? [toast.action] : []), ...(toast.actions ?? [])]}
    <div class="toast" class:error={toast.tone === "error"} role={toast.tone === "error" ? "alert" : "status"}>
      <div class="row">
        <p class="message"><span class="qm-visually-hidden">{KIND[toast.tone]}: </span>{#if toast.tone === "error"}<Badge tone="danger">{""}</Badge>{/if}{qm(toast.message)}</p>
        <IconButton icon={IconClose} label={t("common.dismiss")} onclick={() => toasts.dismiss(toast.id)} />
      </div>
      {#if actions.length > 0}
        <div class="choices">{@render buttons(toast, actions)}</div>
      {/if}
      {#if toast.tone === "progress"}
        {@const job = jobOf(toast)}
        <ProgressBar class="progress" value={job?.progress ?? 0} label={qm(toast.message)} />
        {#if job && job.label && job.label !== toast.message}
          <p class="step">{qm(job.label)}</p>
        {/if}
      {/if}
      {#if toast.details}
        <details>
          <summary>{t("common.details")}</summary>
          <pre>{qm(toast.details)}</pre>
        </details>
      {/if}
    </div>
  {/each}
</div>

<style>
  /* An open dialog keeps clear of the notices, which lie above it (Dialog). */
  :global(:root:has(.toasts .toast)) {
    --qm-notice-w: calc(var(--qm-sidebar-w-open) + var(--qm-space-3));
  }

  :global(:root:has(.toasts.floating .toast)) {
    --qm-notice-w: calc(var(--qm-sidebar-w) + var(--qm-detail-w) + var(--qm-space-5));
  }

  .toasts {
    position: fixed;
    inset: auto auto calc(var(--qm-row-h) + 9px + var(--qm-notice-up, 0px)) 0;
    z-index: var(--qm-z-toast);
    display: flex;
    flex-direction: column;
    width: var(--qm-sidebar-w-open);
    max-height: 50vh;
    /* Undo the browser's popover box. */
    margin: 0;
    padding: 0;
    overflow: visible auto;
    border: 0;
    background: var(--qm-popover);
    color: inherit;
  }

  /* Beside the folded pane they stand on their own, clear of the page's bottom line. */
  .toasts.floating {
    inset: auto auto calc(2 * var(--qm-row-h) + var(--qm-space-2)) calc(var(--qm-sidebar-w) + var(--qm-space-2));
    width: calc(var(--qm-detail-w) + var(--qm-space-2));
    max-height: 80vh;
  }

  .toasts.floating:has(.toast) {
    outline: 1px solid var(--qm-menu-edge);
  }

  .toast {
    padding: 10px var(--qm-space-2) 10px var(--qm-space-4);
    box-shadow: inset 0 1px var(--qm-border);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-2);
  }

  .row > :global(button) {
    margin-top: -4px;
  }

  /* A long word (a URL, a path) wraps inside the notice, so the buttons and Dismiss stay in it. */
  .message {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .error .message {
    color: var(--qm-danger);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: var(--qm-space-2);
  }

  .toasts :global(.progress) {
    margin: var(--qm-space-2) var(--qm-space-2) 0 0;
    width: calc(100% - var(--qm-space-2));
  }

  .step {
    margin: var(--qm-space-1) 0 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  summary {
    cursor: pointer;
  }

  details {
    margin-top: var(--qm-space-2);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  pre {
    margin: var(--qm-space-2) 0 0;
    max-height: calc(var(--qm-row-h) * 5);
    overflow: auto;
    white-space: pre-wrap;
    font-size: var(--qm-text-12);
  }
</style>
