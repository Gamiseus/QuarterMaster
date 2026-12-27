<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLInputAttributes, "value" | "type"> {
    value?: string;
    label: string;
    placeholder?: string;
    type?: "text" | "number" | "password";
    /** Keep the label for screen readers only (a FieldRow already shows it). */
    hideLabel?: boolean;
  }

  let {
    value = $bindable(""),
    label,
    placeholder,
    type = "text",
    hideLabel = false,
    id: idProp,
    oninput,
    class: className = "",
    ...rest
  }: Props = $props();

  const generatedId = $props.id();
  const id = $derived(idProp ?? generatedId);

  function handleInput(e: Event & { currentTarget: EventTarget & HTMLInputElement }) {
    value = e.currentTarget.value;
    oninput?.(e);
  }
</script>

<div class={["field", className]}>
  <label for={id} class={{ "qm-visually-hidden": hideLabel }}>{label}</label>
  <input {...rest} {id} {type} {placeholder} {value} oninput={handleInput} />
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  label {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  input {
    min-width: 0;
    min-height: var(--qm-row-h);
    padding: 0 10px;
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-13);
  }

  input::placeholder {
    color: var(--qm-text-muted);
  }

  input:disabled {
    opacity: 0.5;
  }
</style>
