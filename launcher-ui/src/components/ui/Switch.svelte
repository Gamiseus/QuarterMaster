<script lang="ts">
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

  // A switch toggles on Enter as well as Space (a native checkbox only takes Space).
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    (e.currentTarget as HTMLInputElement).click();
  }
</script>

<span class={["field", className]}>
  <span class="track-box">
    <input
      type="checkbox"
      role="switch"
      {checked}
      {disabled}
      {id}
      aria-labelledby={labelId}
      class="qm-switch-track"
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
    <span class="qm-switch-thumb" aria-hidden="true"></span>
  </span>
  <label for={id} id={labelId} class={["label", { "visually-hidden": hideLabel }]}>{label}</label>
</span>

<style>
  .field {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .track-box {
    position: relative;
    display: inline-flex;
  }

  .track-box:has(:disabled) {
    opacity: 0.5;
  }

  .qm-switch-track {
    appearance: none;
    display: inline-flex;
    width: var(--qm-switch-w);
    height: var(--qm-switch-h);
    margin: 0;
    padding: 2px;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-lg);
    background: var(--qm-raised);
    cursor: pointer;
    transition:
      background var(--qm-dur-fast) var(--qm-ease),
      border-color var(--qm-dur-fast) var(--qm-ease);
  }

  .qm-switch-track:checked {
    border-color: var(--qm-enabled);
    background: var(--qm-enabled);
  }

  .qm-switch-track:disabled {
    cursor: default;
  }

  /* Centred in the track's height, inside its 1px border and 2px padding. */
  .qm-switch-thumb {
    position: absolute;
    top: calc((var(--qm-switch-h) - var(--qm-switch-thumb)) / 2);
    left: 3px;
    display: block;
    width: var(--qm-switch-thumb);
    height: var(--qm-switch-thumb);
    border-radius: var(--qm-radius-lg);
    background: var(--qm-text-muted);
    pointer-events: none;
    transition:
      transform var(--qm-dur-fast) var(--qm-ease),
      background var(--qm-dur-fast) var(--qm-ease);
  }

  .qm-switch-track:checked + .qm-switch-thumb {
    /* Travel = track width less track height (the thumb sits in a square of the track height). */
    transform: translateX(calc(var(--qm-switch-w) - var(--qm-switch-h)));
    background: var(--qm-accent-contrast);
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
