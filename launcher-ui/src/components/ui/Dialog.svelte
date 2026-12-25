<script lang="ts" module>
  /** Open dialogs, the last on top: Escape belongs to the top one. */
  const openStack: HTMLDialogElement[] = [];
</script>

<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { BitsConfig, Portal } from "bits-ui";
  import { tick, type Snippet } from "svelte";
  import { IconClose } from "../icons";
  import IconButton from "./IconButton.svelte";

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    /** Action row, usually Buttons. */
    footer?: Snippet;
    /** "first" focuses the first control in the body on open; "content" focuses the dialog itself. Never Close. */
    initialFocus?: "first" | "content";
    /** "lg" widens the dialog to --qm-dialog-lg; "xl" to --qm-dialog-xl and most of the window's
     * height, with a body that fills it (both clamped to the viewport). */
    size?: "md" | "lg" | "xl";
    /** False keeps the dialog open: Escape, an outside click and Close do nothing (e.g. while a confirm runs). */
    dismissible?: boolean;
    /** True: only the Close button (and the dialog's own buttons) close it; Escape and a click outside do nothing.
     * For dialogs where a stray click would lose a choice or typed text. */
    explicitClose?: boolean;
    children?: Snippet;
  }

  let {
    open = $bindable(false),
    title,
    description,
    footer,
    initialFocus = "first",
    size = "md",
    dismissible = true,
    explicitClose = false,
    children,
  }: Props = $props();

  const uid = $props.id();
  let body = $state<HTMLElement | null>(null);
  let content = $state<HTMLDialogElement | null>(null);

  const FOCUSABLE =
    'a[href], input, select, textarea, button, [contenteditable]:not([contenteditable="false"]), [tabindex="0"]';

  function usable(el: HTMLElement): boolean {
    if (el.closest("[hidden], [inert]") || (el as HTMLInputElement).type === "hidden") return false;
    if ((el as HTMLButtonElement).disabled || el.getAttribute("aria-disabled") === "true") return false;
    return true;
  }

  /** Tab order inside the dialog, header included. */
  function tabbables(): HTMLElement[] {
    return [...(content?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])].filter((el) => usable(el) && el.tabIndex >= 0);
  }

  /** Keeps Tab and Shift+Tab inside and wraps both ways (a modal dialog alone lets Tab leave the page). */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Tab" || !content) return;
    const items = tabbables();
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement;
    if (!first || !last) {
      e.preventDefault();
      content.focus();
    } else if (e.shiftKey && (active === first || active === content)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (active === last || active === content)) {
      e.preventDefault();
      first.focus();
    }
  }

  function close() {
    if (dismissible) open = false;
  }

  /** Escape closes the top dialog unless something inside (an open menu or list) already used it. Runs on the
   * window, after bits-ui's own Escape handling on the document. */
  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented || !content || openStack.at(-1) !== content) return;
    // The browser's own close request would ignore dismissible and explicitClose.
    e.preventDefault();
    if (!explicitClose) close();
  }

  /** A press on the backdrop (the dialog element itself, outside its box) closes it; with a menu or list open
   * inside, that press only closes the menu. */
  function onpointerdown(e: PointerEvent) {
    if (e.target !== content || !content || explicitClose) return;
    const r = content.getBoundingClientRect();
    const inside = e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    if (!inside && !content.querySelector('[role="menu"], [role="listbox"]')) close();
  }

  /** Open focus goes to a usable `[data-autofocus]` control anywhere in the dialog, else the first usable control in
   * the body (or the dialog itself); never to Close, whose tooltip would pop up. */
  function focusInitial() {
    const marked = [...(content?.querySelectorAll<HTMLElement>("[data-autofocus]") ?? [])].find(usable);
    const first =
      marked ??
      (initialFocus === "first"
        ? [...(body?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])].find(usable)
        : undefined);
    (first ?? content)?.focus();
    // A control that refused focus must not leave it outside the dialog.
    if (content && !content.contains(document.activeElement)) content.focus();
  }

  /** Takes a closed dialog off the stack at once (the browser's close event comes a task later, and an Escape
   * pressed meanwhile must reach the dialog below). The browser puts focus back where it was before the dialog
   * opened; when that control is gone or disabled, focus goes to the dialog below instead of the page. */
  function unstack(dialog: HTMLDialogElement) {
    const i = openStack.indexOf(dialog);
    if (i < 0) return;
    openStack.splice(i, 1);
    const below = openStack.at(-1);
    if (below && !below.contains(document.activeElement)) below.focus();
  }

  $effect(() => {
    const dialog = content;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      openStack.push(dialog);
      // After the body's controls are mounted and bound.
      void tick().then(focusInitial);
    } else if (!open && dialog.open) {
      dialog.close();
      unstack(dialog);
    }
  });

  // A caller that unmounts the dialog while it is open must not leave it on the stack.
  $effect(() => {
    const dialog = content;
    return () => {
      if (dialog) unstack(dialog);
    };
  });

  /** The dialog closed (by the effect above, or by the browser): drop it from the stack and report it. */
  function onclose() {
    if (content) unstack(content);
    if (open) open = false;
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<Portal to="body">
  <!-- bits-ui menus turn pointer events off on the body while open; a dialog opened from one must still take clicks. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <dialog
    bind:this={content}
    class={["qm-dialog", `qm-dialog-${size}`]}
    style:pointer-events="auto"
    tabindex={-1}
    aria-labelledby="{uid}-title"
    aria-describedby={description ? `${uid}-description` : undefined}
    {onkeydown}
    {onpointerdown}
    {onclose}
  >
    {#if open}
      <!-- Menus, lists and tooltips inside open in the dialog, so they stay above it and usable. -->
      <BitsConfig defaultPortalTo={content ?? undefined}>
        <header class="head">
          <h2 id="{uid}-title" class="qm-dialog-title">{title}</h2>
          <IconButton icon={IconClose} label={t("common.close")} disabled={!dismissible} onclick={close} />
        </header>
        {#if description}
          <p id="{uid}-description" class="qm-dialog-description">{description}</p>
        {/if}
        {#if children}
          <div class="body" bind:this={body}>{@render children()}</div>
        {/if}
        {#if footer}
          <footer class="footer">{@render footer()}</footer>
        {/if}
      </BitsConfig>
    {/if}
  </dialog>
</Portal>

<style>
  /* The dialog is portalled out of this component, so its rules are global. */
  :global(.qm-dialog::backdrop) {
    background: var(--qm-shade);
  }

  :global(.qm-dialog) {
    --width: min(var(--want, var(--qm-dialog-md)), 100vw - var(--qm-notice-w, var(--qm-space-3)) - var(--qm-space-3));
    top: 50%;
    left: max((100vw - var(--width)) / 2, var(--qm-notice-w, var(--qm-space-3)));
    flex-direction: column;
    gap: var(--qm-space-3);
    width: var(--width);
    max-width: none;
    max-height: calc(100vh - var(--qm-space-6));
    margin: 0;
    padding: 0;
    overflow: visible;
    transform: translateY(-50%);
    border: 1px solid var(--qm-menu-edge);
    border-radius: var(--qm-radius-lg);
    background: var(--qm-popover);
    color: var(--qm-text);
    /* Fields stand out from the dialog as they do from the page. */
    --qm-field: var(--qm-canvas);
  }

  /* Only while open: an author display would override the browser's hiding of a closed dialog. */
  :global(.qm-dialog[open]) {
    display: flex;
  }

  :global(.qm-dialog.qm-dialog-lg) {
    --want: var(--qm-dialog-lg);
  }

  :global(.qm-dialog.qm-dialog-xl) {
    --want: var(--qm-dialog-xl);
    height: min(52rem, calc(100vh - var(--qm-space-6)));
  }

  :global(.qm-dialog-xl) .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  :global(.qm-dialog:focus-visible) {
    box-shadow: none;
  }

  .head {
    display: flex;
    flex: none;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--qm-space-3);
    padding: var(--qm-space-3) var(--qm-space-5);
    border-bottom: 1px solid var(--qm-border);
  }

  .head > h2 {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .head > :global(:last-child) {
    margin: -2px -6px 0 0;
  }

  :global(.qm-dialog-title) {
    font-family: var(--qm-font-display);
    font-size: var(--qm-text-20);
    line-height: 1.25;
  }

  :global(.qm-dialog-description) {
    flex: none;
    margin: 0;
    padding: 0 var(--qm-space-5);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
    overflow-wrap: anywhere;
  }

  :global(.qm-dialog-description:last-child) {
    padding-bottom: var(--qm-space-5);
  }

  .body {
    padding: 2px var(--qm-space-5);
    overflow: auto;
  }

  .body:last-child {
    padding-bottom: var(--qm-space-5);
  }

  .footer {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    padding: var(--qm-space-3) var(--qm-space-5);
    border-top: 1px solid var(--qm-border);
  }
</style>
