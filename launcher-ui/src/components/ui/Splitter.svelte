<script lang="ts">
  interface Props {
    /** The size it controls, in px (bindable). */
    value: number;
    min: number;
    max: number;
    label: string;
    /** Double click: back to the default size. */
    onreset?: () => void;
    /** "vertical" (the default): a bar between columns, sizing a width; "horizontal": a bar
     * between rows, sizing a height. */
    orientation?: "vertical" | "horizontal";
    /** The size is that of what stands after the bar, not before it. */
    after?: boolean;
    class?: string;
  }

  let { value = $bindable(), min, max, label, onreset, orientation = "vertical", after = false, class: className = "" }: Props = $props();
  const across = $derived(orientation === "horizontal");

  const STEP = 16;
  const sign = $derived(after ? -1 : 1);

  let drag: { pointerId: number; start: number; startValue: number } | null = null;

  const clamp = (v: number) => Math.min(max, Math.max(min, Math.round(v)));

  function onkeydown(e: KeyboardEvent) {
    const next =
      e.key === (across ? "ArrowUp" : "ArrowLeft") ? value - sign * STEP
      : e.key === (across ? "ArrowDown" : "ArrowRight") ? value + sign * STEP
      : e.key === "Home" ? min
      : e.key === "End" ? max
      : null;
    if (next === null) return;
    e.preventDefault();
    value = clamp(next);
  }

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    drag = { pointerId: e.pointerId, start: across ? e.clientY : e.clientX, startValue: value };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    e.preventDefault();
  }

  function onpointermove(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    value = clamp(drag.startValue + sign * ((across ? e.clientY : e.clientX) - drag.start));
  }

  function end(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    (e.currentTarget as HTMLElement).releasePointerCapture?.(e.pointerId);
    drag = null;
  }
</script>

<!-- A bar between two columns (or rows): drag, arrow keys (16 px), Home and End; double click resets.
     A focusable separator is an interactive ARIA widget (a window splitter); Svelte does not know that. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={["qm-splitter", across && "across", className]}
  role="separator"
  aria-orientation={orientation}
  aria-label={label}
  aria-valuenow={value}
  aria-valuemin={min}
  aria-valuemax={max}
  tabindex="0"
  {onkeydown}
  {onpointerdown}
  {onpointermove}
  onpointerup={end}
  onpointercancel={end}
  ondblclick={() => onreset?.()}
></div>

<style>
  /* Takes no room: a line shows under the pointer or with the keyboard on it. */
  .qm-splitter {
    position: relative;
    z-index: 3;
    flex: none;
    width: 7px;
    margin: 0 -4px 0 -3px;
    cursor: col-resize;
    touch-action: none;
  }

  .qm-splitter.across {
    width: auto;
    height: 7px;
    margin: -3px 0 -4px;
    cursor: row-resize;
  }

  .qm-splitter:focus-visible {
    box-shadow: none;
  }

  .qm-splitter:is(:hover, :focus-visible)::after {
    content: "";
    position: absolute;
    inset: 0 2px;
    background: var(--qm-text-muted);
  }

  .qm-splitter.across:is(:hover, :focus-visible)::after {
    inset: 2px 0;
  }
</style>
