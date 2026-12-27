<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { errorText } from "../../lib/api";
  import { untrack, type Snippet } from "svelte";
  import { Button, Dialog, TextField } from "../../components/ui";

  interface Props {
    open?: boolean;
    title: string;
    label: string;
    submitLabel: string;
    description?: string;
    disabled?: boolean;
    /** The field's value each time the dialog opens. */
    initial?: string;
    /** Why a name was refused stands under it, for those that say so nowhere else. */
    says?: boolean;
    /** More fields under the name. */
    children?: Snippet;
    onsubmit: (name: string) => void | Promise<void>;
  }

  let { open = $bindable(false), title, label, submitLabel, description, disabled = false, initial = "", says = false, children, onsubmit }: Props =
    $props();

  const uid = $props.id();
  const formId = `${uid}-form`;
  let name = $state("");
  let busy = $state(false);
  let why = $state("");
  const valid = $derived(name.trim().length > 0);

  $effect(() => {
    if (open) untrack(() => ((name = initial), (why = "")));
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!valid || busy || disabled) return;
    busy = true;
    try {
      await onsubmit(name.trim());
      open = false;
    } catch (e) {
      if (says) why = qm(errorText(e));
      // Routed to a toast by call(); keep the dialog open so the name can be fixed.
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open {title} {description}>
  <form id={formId} onsubmit={submit}>
    <TextField {label} bind:value={name} oninput={() => (why = "")} aria-invalid={why ? "true" : undefined} aria-describedby={why ? `${uid}-why` : undefined} />
    {#if why}<p id="{uid}-why" class="why" role="alert">{why}</p>{/if}
    {@render children?.()}
  </form>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" type="submit" form={formId} disabled={!valid || busy || disabled}>{submitLabel}</Button>
  {/snippet}
</Dialog>

<style>
  .why {
    margin: var(--qm-space-1) 0 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }
</style>
