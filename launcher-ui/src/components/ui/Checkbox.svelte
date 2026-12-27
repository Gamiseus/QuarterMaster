<script lang="ts">
  interface Props {
    checked?: boolean;
    label: string;
    hideLabel?: boolean;
    disabled?: boolean;
    class?: string;
    id?: string;
    /** Makes the change, in place of a binding; a promise is waited for. */
    onCheckedChange?: (checked: boolean) => unknown;
    [key: string]: unknown;
  }

  let {
    checked = $bindable(false),
    label,
    hideLabel = false,
    disabled = false,
    id: idProp,
    class: className = "",
    onCheckedChange,
    ...rest
  }: Props = $props();

  const uid = $props.id();
  const labelId = `${uid}-label`;
  const id = $derived(idProp ?? `${uid}-control`);

  // A checkbox toggles on Space only; Enter must not submit a surrounding form.
  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter") e.preventDefault();
  }
</script>

<span class={["field", className]}>
  <input
    type="checkbox"
    {checked}
    {disabled}
    {id}
    aria-labelledby={labelId}
    class="qm-check"
    {...rest}
    {onkeydown}
    onchange={async (e) => {
      const box = e.currentTarget;
      try {
        if (onCheckedChange) await onCheckedChange(box.checked);
        else checked = box.checked;
      } finally {
        // Refused, failed or not decided yet: it shows what is so, not what was pressed.
        box.checked = checked;
      }
    }}
  />
  <label for={id} id={labelId} class={["label", { "qm-visually-hidden": hideLabel }]}>{label}</label>
</span>

<style>
  .field {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .label {
    font-size: var(--qm-text-13);
  }
</style>
