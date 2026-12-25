<script lang="ts">
  interface Props {
    checked?: boolean;
    /** Neither on nor off: some of what it stands for is on. */
    indeterminate?: boolean;
    label: string;
    hideLabel?: boolean;
    disabled?: boolean;
    class?: string;
    id?: string;
    onCheckedChange?: (checked: boolean) => void;
    [key: string]: unknown;
  }

  let {
    checked = $bindable(false),
    indeterminate = false,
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

  // A switch toggles on Enter as well as Space (a native checkbox only takes Space).
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    (e.currentTarget as HTMLInputElement).click();
  }
</script>

<span class={["field", className]}>
  <input
    type="checkbox"
    role="switch"
    {checked}
    {indeterminate}
    {disabled}
    {id}
    aria-labelledby={labelId}
    class="qm-check"
    {...rest}
    {onkeydown}
    onchange={(e) => {
      const next = e.currentTarget.checked;
      checked = next;
      onCheckedChange?.(next);
      // A bound setter that refuses the change keeps the old value: show that one again.
      e.currentTarget.checked = checked;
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
