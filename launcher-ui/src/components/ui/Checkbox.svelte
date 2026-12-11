<script lang="ts">
  import IconCheck from "../icons/IconCheck.svelte";

  interface Props {
    checked?: boolean;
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
  <span class="box">
    <input
      type="checkbox"
      {checked}
      {disabled}
      {id}
      aria-labelledby={labelId}
      class="qm-checkbox-box"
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
    {#if checked}
      <span class="mark" aria-hidden="true"><IconCheck /></span>
    {/if}
  </span>
  <label for={id} id={labelId} class={["label", { "visually-hidden": hideLabel }]}>{label}</label>
</span>

<style>
  .field {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .box {
    position: relative;
    display: inline-flex;
  }

  .qm-checkbox-box {
    appearance: none;
    display: inline-flex;
    width: var(--qm-control-box);
    height: var(--qm-control-box);
    margin: 0;
    padding: 0;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    cursor: pointer;
    transition:
      background var(--qm-dur-fast) var(--qm-ease),
      border-color var(--qm-dur-fast) var(--qm-ease);
  }

  .qm-checkbox-box:hover:not(:disabled) {
    border-color: var(--qm-accent);
  }

  .qm-checkbox-box:checked {
    border-color: var(--qm-accent);
    background: var(--qm-accent);
  }

  .qm-checkbox-box:disabled {
    cursor: default;
  }

  .box:has(:disabled) {
    opacity: 0.5;
  }

  .mark {
    position: absolute;
    inset: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--qm-accent-contrast);
    pointer-events: none;
  }

  .label {
    font-size: var(--qm-text-13);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
