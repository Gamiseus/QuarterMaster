<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { jobs } from "../lib/stores/jobs.svelte";
  import { toasts, type Toast, type ToastAction } from "../lib/stores/toasts.svelte";
  import { IconClose } from "./icons";
  import { Badge, Button, IconButton, ProgressBar } from "./ui";

  const BADGE = $derived({ info: t("settings.appearance_card.sample_info"), error: t("modengine.common.error"), progress: t("toasts.working") });
  const TONE = { info: "info", error: "danger", progress: "neutral" } as const;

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

<div class="toasts" popover={topLayer ? "manual" : undefined} bind:this={list} aria-live="polite">
  {#each toasts.items as toast (toast.id)}
    {@const actions = [...(toast.action ? [toast.action] : []), ...(toast.actions ?? [])]}
    <div class="toast" class:error={toast.tone === "error"} role={toast.tone === "error" ? "alert" : "status"}>
      <div class="row">
        <Badge tone={TONE[toast.tone]}>{BADGE[toast.tone]}</Badge>
        <p class="message">{qm(toast.message)}</p>
        {#if actions.length === 1}{@render buttons(toast, actions)}{/if}
        <IconButton icon={IconClose} label={t("common.dismiss")} onclick={() => toasts.dismiss(toast.id)} />
      </div>
      {#if actions.length > 1}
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
  .toasts {
    position: fixed;
    inset: auto var(--qm-space-4) var(--qm-space-4) auto;
    z-index: var(--qm-z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    width: calc(var(--qm-detail-w) + var(--qm-space-2));
    /* Undo the browser's popover box. */
    margin: 0;
    padding: 0;
    overflow: visible;
    border: 0;
    background: transparent;
    color: inherit;
  }

  .toast {
    padding: var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-left: 3px solid var(--qm-accent);
    border-radius: var(--qm-radius-md);
    background: var(--qm-popover);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
  }

  .toast.error {
    border-left-color: var(--qm-danger);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  /* A long word (a URL, a path) wraps inside the toast, so the buttons and Dismiss stay in it. */
  .message {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .row > :global(:is(button, .badge)) {
    flex: none;
  }

  /* Several buttons get a line of their own, so the message keeps its width. */
  .choices {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--qm-space-2);
    margin-top: var(--qm-space-2);
  }

  .toasts :global(.progress) {
    margin-top: var(--qm-space-2);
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
